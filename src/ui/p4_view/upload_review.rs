use super::*;

pub(super) fn render_p4_upload_review_viewport(
    app: &mut VersioningApp,
    ctx: &egui::Context,
    close: &mut bool,
    run_submit_batches: &mut Option<Vec<crate::vcs_p4::UploadBatch>>,
    run_shelve_batches: &mut Option<Vec<crate::vcs_p4::UploadBatch>>,
) {
        ctx.show_viewport_immediate(
            egui::ViewportId::from_hash_of("p4_upload_review_viewport"),
            egui::ViewportBuilder::default()
                .with_title("Upload Review & Dry-Run")
                .with_inner_size([960.0, 680.0])
                .with_min_inner_size([620.0, 480.0])
                .with_resizable(true),
            |vctx, _class| {
                if vctx.input(|i| i.viewport().close_requested()) {
                    *close = true;
                }
                if app.p4_benchmark_busy || app.p4_preview_loading || app.p4_diff_busy {
                    vctx.request_repaint_after(std::time::Duration::from_millis(120));
                }
                if app.p4_preview_loading {
                    vctx.request_repaint();
                } else {
                    app.ensure_p4_preview_cache();
                    app.ensure_p4_preview_filtered_indices();
                }
                let stream_lbl = app
                    .p4_snapshot
                    .as_ref()
                    .and_then(|s| s.info.get("Client stream").cloned())
                    .unwrap_or_else(|| "P4 depot".to_string());
                let (selected_cnt, total_upload_bytes, add_cnt, edit_cnt, del_cnt, blocked_cnt, has_sel_blocked, has_sel_large) =
                    app.p4_cached_stats;
                let total_guards_cnt = app.p4_preview_items.len();
                let phase_count = app.p4_cached_phases.len();
                let custom_speed = app
                    .p4_custom_speed_mb_s
                    .trim()
                    .parse::<f64>()
                    .ok()
                    .filter(|v| *v > 0.0 && v.is_finite());
                let speed_mb_s = custom_speed.unwrap_or_else(|| match &app.p4_benchmark {
                    Some(Ok(b)) => if app.p4_use_parallel { b.parallel_mb_s } else { b.single_mb_s },
                    _ => if app.p4_use_parallel { 36.0 } else { 15.0 },
                });
                let base_secs = crate::vcs_p4::estimate_upload_secs(
                    selected_cnt,
                    total_upload_bytes,
                    phase_count.max(1),
                    speed_mb_s,
                );
                let total_eta_human = crate::vcs_p4::format_eta_human(base_secs);

                let real_conflicts: Vec<String> = match &app.p4_submit_conflicts {
                    Some(Ok(lines)) => lines
                        .iter()
                        .filter(|l| {
                            let t = l.trim();
                            !t.is_empty() && !t.to_ascii_lowercase().contains("no file(s) to resolve")
                        })
                        .cloned()
                        .collect(),
                    _ => Vec::new(),
                };

                let conflict_clear = !app.p4_submit_conflict_busy
                    && matches!(&app.p4_submit_conflicts, Some(Ok(_)) if real_conflicts.is_empty());
                let can_shelve = app.p4_dev_mode
                    && selected_cnt > 0
                    && !has_sel_blocked
                    && !app.p4_submit_desc.trim().is_empty()
                    && app.p4_submit_confirmed_warning;
                let can_submit = can_shelve
                    && conflict_clear
                    && !app.p4_submit_desc.trim().is_empty()
                    && (!has_sel_large || app.p4_submit_allow_large)
                    && app.p4_submit_confirmed_warning;

                // Pin sticky bottom footer FIRST so it is always visible regardless of body height
                egui::TopBottomPanel::bottom("p4_vp_sticky_footer")
                    .min_height(46.0)
                    .frame(
                        egui::Frame::new()
                            .fill(theme::SIDEBAR)
                            .stroke(egui::Stroke::new(1.0_f32, theme::BORDER))
                            .inner_margin(egui::Margin::symmetric(14, 10)),
                    )
                    .show(vctx, |ui| {
                        ui.horizontal_centered(|ui| {
                            if ui
                                .button("Cancel")
                                .on_hover_text("Close this window without making any changes.")
                                .clicked()
                            {
                                app.p4_ai_submit_note = None;
                                *close = true;
                            }
                            if ui
                                .add_enabled(selected_cnt > 0, egui::Button::new("Test First (Dry Run)"))
                                .on_hover_text("Simulates all upload phases locally and logs commands to Live Console. Nothing is uploaded to Perforce.")
                                .clicked()
                            {
                                let desc = app.p4_submit_desc.clone();
                                let batches_copy = app.p4_cached_phases.clone();
                                app.simulate_batches_to_console(&desc, &batches_copy);
                                app.p4_modal_tab = 0;
                            }
                            if ui
                                .add_enabled(selected_cnt > 0, egui::Button::new("Export Report"))
                                .on_hover_text("Save upload plan report (.md or .json) to disk for team review.")
                                .clicked()
                            {
                                if let Some(path) = rfd::FileDialog::new()
                                    .set_file_name("depotlens_upload_report.md")
                                    .add_filter("Markdown Report", &["md"])
                                    .add_filter("JSON Report", &["json"])
                                    .save_file()
                                {
                                    let is_json = path.extension().and_then(|e| e.to_str()).map(|e| e.eq_ignore_ascii_case("json")).unwrap_or(false);
                                    let content = if is_json {
                                        let phases: Vec<serde_json::Value> = app.p4_cached_phases.iter().map(|b| serde_json::json!({
                                            "index": b.index, "total": b.total, "label": b.label,
                                            "files": b.files.len(), "bytes": b.total_bytes,
                                            "add": b.add_count, "edit": b.edit_count, "delete": b.delete_count
                                        })).collect();
                                        serde_json::json!({
                                            "stream": stream_lbl, "selected_files": selected_cnt,
                                            "total_bytes": total_upload_bytes, "eta": total_eta_human,
                                            "phases": phases
                                        }).to_string()
                                    } else {
                                        let mut md = format!("# DepotLens Upload Report\n\n- **Stream**: `{stream_lbl}`\n- **Files**: {selected_cnt} (+{add_cnt} M{edit_cnt} -{del_cnt})\n- **Total Size**: {}\n- **Est. Upload Time**: {total_eta_human}\n- **Phases**: {phase_count}\n\n## Phases\n", crate::vcs_p4::format_size_bytes(total_upload_bytes));
                                        for b in &app.p4_cached_phases {
                                            md.push_str(&format!("- Phase {}/{} **{}**: {} files (+{} M{} -{}), {}\n", b.index, b.total, b.label, b.files.len(), b.add_count, b.edit_count, b.delete_count, crate::vcs_p4::format_size_bytes(b.total_bytes)));
                                        }
                                        md
                                    };
                                    let _ = std::fs::write(&path, content);
                                }
                            }
                            if ui
                                .add_enabled(can_shelve, egui::Button::new("Shelve Draft"))
                                .on_hover_text("Uploads your files as private shelved CLs on the server (requires warning confirmation).")
                                .on_disabled_hover_text("Switch to Write mode, enter description, and confirm the warning checkbox on tab 2.")
                                .clicked()
                            {
                                *run_shelve_batches = Some(app.p4_cached_phases.clone());
                                app.p4_ai_submit_note = None;
                                *close = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if app.p4_modal_tab == 0 {
                                    if ui
                                        .add(
                                            egui::Button::new(RichText::new("Next: Describe & Upload →").strong().color(theme::ACCENT_TEXT))
                                                .fill(theme::ACCENT)
                                                .corner_radius(egui::CornerRadius::same(6))
                                                .min_size(Vec2::new(190.0, 28.0)),
                                        )
                                        .on_hover_text("Continue to write the commit message and confirm upload.")
                                        .clicked()
                                    {
                                        app.p4_modal_tab = 1;
                                    }
                                } else {
                                    let submit_lbl = format!("Upload Now ({}p • {})", phase_count, selected_cnt);
                                    if ui
                                        .add_enabled(
                                            can_submit,
                                            egui::Button::new(RichText::new(submit_lbl).strong().color(if can_submit { theme::ACCENT_TEXT } else { theme::MUTED }))
                                                .fill(if can_submit { theme::ACCENT } else { theme::BTN })
                                                .corner_radius(egui::CornerRadius::same(6))
                                                .min_size(Vec2::new(210.0, 28.0)),
                                        )
                                        .on_hover_text("Starts uploading all phases to Perforce with realtime output in Live Console.")
                                        .on_disabled_hover_text(if !app.p4_dev_mode {
                                            "Switch to Write mode in the main window to enable real uploads."
                                        } else {
                                            "Resolve conflicts, enter description, and confirm the warning checkbox."
                                        })
                                        .clicked()
                                    {
                                        *run_submit_batches = Some(app.p4_cached_phases.clone());
                                        app.p4_ai_submit_note = None;
                                        *close = true;
                                    }
                                    if ui
                                        .button("← Back")
                                        .on_hover_text("Return to review phases and selected files.")
                                        .clicked()
                                    {
                                        app.p4_modal_tab = 0;
                                    }
                                }
                            });
                        });
                    });

                egui::CentralPanel::default()
                    .frame(egui::Frame::new().fill(theme::BG).inner_margin(egui::Margin::same(14)))
                    .show(vctx, |ui| {

                        let _ = (total_guards_cnt, blocked_cnt);

                        let is_safe = !app.p4_submit_conflict_busy && real_conflicts.is_empty() && !has_sel_blocked;
                        let safe_col = if is_safe { theme::ADDED } else { theme::ERROR };
                        let safe_txt = if app.p4_submit_conflict_busy {
                            "Checking...".to_string()
                        } else if !real_conflicts.is_empty() {
                            format!("CONFLICTS ({})", real_conflicts.len())
                        } else if has_sel_blocked {
                            format!("BLOCKED ({})", blocked_cnt)
                        } else {
                            "READY • No Conflicts".to_string()
                        };
                        let latest_ping = app.p4_benchmark.as_ref().and_then(|r| r.as_ref().ok()).map(|b| b.ping_ms);
                        let phase_bars: Vec<(String, usize, usize, usize)> = app
                            .p4_cached_phases
                            .iter()
                            .take(8)
                            .map(|b| (format!("P{}", b.index), b.add_count, b.edit_count, b.delete_count))
                            .collect();
                        let total_size_str = crate::vcs_p4::format_size_bytes(total_upload_bytes);

                        // Top floating pill bar: 2-step pill tabs + Safety Pill + Auto-Batch & Parallel x4
                        let mut recheck_conflicts = false;
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);
                            let tab_items = vec![
                                (0u8, format!("1. Review Plan ({selected_cnt})"), "Inspect upload phases and select which files to include."),
                                (1u8, "2. Describe & Upload".to_string(), "Write commit description and confirm upload."),
                            ];
                            workspace_shell::render_pill_tabs(ui, &mut app.p4_modal_tab, &tab_items);

                            egui::Frame::new()
                                .fill(if is_safe { theme::ADDED_BG } else { theme::ERROR_BG })
                                .stroke(egui::Stroke::new(1.0_f32, safe_col))
                                .corner_radius(egui::CornerRadius::same(14))
                                .inner_margin(egui::Margin::symmetric(10, 3))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 6.0;
                                        ui.label(RichText::new(&safe_txt).strong().size(10.5).color(safe_col));
                                        if ui
                                            .small_button("Recheck")
                                            .on_hover_text("Re-run `p4 resolve -n` to check for conflicts against the depot head.")
                                            .clicked()
                                        {
                                            recheck_conflicts = true;
                                        }
                                    });
                                });

                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.spacing_mut().item_spacing.x = 8.0;
                                ui.checkbox(&mut app.p4_use_parallel, RichText::new("Parallel x4").size(10.5))
                                    .on_hover_text("Uploads 4 files simultaneously to Perforce (3-4x faster for large UE5 folders).");
                                if ui
                                    .checkbox(&mut app.p4_auto_batch, RichText::new("Auto-Batch").size(10.5))
                                    .on_hover_text("Automatically splits large uploads into safe per-folder phases to prevent timeouts.")
                                    .changed()
                                {
                                    app.p4_preview_rev = app.p4_preview_rev.wrapping_add(1);
                                }
                                let ph_act = app.p4_review_show_phases;
                                if ui
                                    .add(
                                        egui::Button::new(RichText::new("Phases").size(10.0).color(if ph_act { theme::ACCENT } else { theme::MUTED }))
                                            .fill(if ph_act { theme::NAV_ACTIVE_BG } else { theme::PANEL })
                                            .stroke(egui::Stroke::new(1.0_f32, if ph_act { theme::ACCENT } else { theme::BORDER }))
                                            .corner_radius(egui::CornerRadius::same(10)),
                                    )
                                    .on_hover_text("Show or hide the Upload Phases panel.")
                                    .clicked()
                                {
                                    app.p4_review_show_phases = !app.p4_review_show_phases;
                                }
                                let ov_act = app.p4_review_show_hero;
                                if ui
                                    .add(
                                        egui::Button::new(RichText::new("Overview").size(10.0).color(if ov_act { theme::ACCENT } else { theme::MUTED }))
                                            .fill(if ov_act { theme::NAV_ACTIVE_BG } else { theme::PANEL })
                                            .stroke(egui::Stroke::new(1.0_f32, if ov_act { theme::ACCENT } else { theme::BORDER }))
                                            .corner_radius(egui::CornerRadius::same(10)),
                                    )
                                    .on_hover_text("Show or hide the Overview Bento cards.")
                                    .clicked()
                                {
                                    app.p4_review_show_hero = !app.p4_review_show_hero;
                                }
                            });
                        });
                        if recheck_conflicts {
                            app.check_p4_submit_conflicts();
                        }

                        ui.add_space(10.0);

                        // Responsive Hero Bento Row on Tab 0
                        if app.p4_modal_tab == 0 && app.p4_review_show_hero {
                            let avail_w = ui.available_width();
                            if avail_w >= 700.0 {
                                let gap = 10.0;
                                let left_w = (avail_w - gap) * 0.64;
                                let right_w = (avail_w - gap) - left_w;
                                ui.horizontal_top(|ui| {
                                    ui.spacing_mut().item_spacing.x = gap;
                                    ui.allocate_ui_with_layout(
                                        Vec2::new(left_w, 0.0),
                                        egui::Layout::top_down(egui::Align::Min),
                                        |ui| {
                                            workspace_shell::render_bento_phase_chart(
                                                ui,
                                                selected_cnt,
                                                &total_size_str,
                                                add_cnt,
                                                edit_cnt,
                                                del_cnt,
                                                &phase_bars,
                                                app.p4_review_hero_chart_h,
                                            );
                                        },
                                    );
                                    ui.allocate_ui_with_layout(
                                        Vec2::new(right_w, 0.0),
                                        egui::Layout::top_down(egui::Align::Min),
                                        |ui| {
                                            workspace_shell::render_bento_eta_sparkline(
                                                ui,
                                                &total_eta_human,
                                                speed_mb_s,
                                                latest_ping,
                                                app.p4_benchmark_busy,
                                                &app.p4_ping_history,
                                                &mut app.p4_custom_speed_mb_s,
                                                app.p4_review_hero_chart_h,
                                            );
                                        },
                                    );
                                });
                            } else {
                                workspace_shell::render_bento_phase_chart(
                                    ui,
                                    selected_cnt,
                                    &total_size_str,
                                    add_cnt,
                                    edit_cnt,
                                    del_cnt,
                                    &phase_bars,
                                    app.p4_review_hero_chart_h,
                                );
                                ui.add_space(8.0);
                                workspace_shell::render_bento_eta_sparkline(
                                    ui,
                                    &total_eta_human,
                                    speed_mb_s,
                                    latest_ping,
                                    app.p4_benchmark_busy,
                                    &app.p4_ping_history,
                                    &mut app.p4_custom_speed_mb_s,
                                    app.p4_review_hero_chart_h,
                                );
                            }
                            workspace_shell::render_horizontal_splitter(
                                ui,
                                "p4_vp_hero_split",
                                &mut app.p4_review_hero_chart_h,
                                40.0,
                                180.0,
                                false,
                                64.0,
                            );
                        }



                        if app.p4_modal_tab == 0 {
                            // 1-click Source Switcher for Dry-Run / Review
                            let opened_cnt_s = app.p4_snapshot.as_ref().map(|s| s.opened.len()).unwrap_or(0);
                            let checked_cnt_s = app.p4_checked_files.len();
                            let vis_cnt_s = app.p4_visible_items.len();
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing.x = 5.0;
                                ui.label(RichText::new("Source:").size(10.5).color(theme::MUTED));
                                for (sid, slbl) in [
                                    (0u8, format!("Opened ({opened_cnt_s})")),
                                    (1u8, format!("Checked ({checked_cnt_s})")),
                                    (2u8, format!("Active Scope ({vis_cnt_s})")),
                                ] {
                                    let sact = app.p4_preview_source == sid;
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                RichText::new(slbl)
                                                    .size(10.0)
                                                    .color(if sact { theme::ACCENT } else { theme::MUTED }),
                                            )
                                            .fill(if sact { theme::NAV_ACTIVE_BG } else { theme::PANEL })
                                            .stroke(egui::Stroke::new(
                                                1.0_f32,
                                                if sact { theme::ACCENT } else { theme::BORDER },
                                            ))
                                            .corner_radius(egui::CornerRadius::same(4)),
                                        )
                                        .clicked()
                                    {
                                        app.reload_p4_preview_source(sid);
                                    }
                                }
                            });
                            ui.add_space(6.0);

                            // Inline Dry-Run Simulation Result Banner (window stays open!)
                            if !app.p4_dry_run_lines.is_empty() {
                                let mut clear_dry = false;
                                egui::Frame::new()
                                    .fill(theme::ADDED_BG)
                                    .stroke(egui::Stroke::new(1.0_f32, theme::ADDED))
                                    .corner_radius(egui::CornerRadius::same(6))
                                    .inner_margin(egui::Margin::symmetric(10, 6))
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                RichText::new("DRY-RUN PASSED — Zero changes sent to depot")
                                                    .strong()
                                                    .size(10.5)
                                                    .color(theme::ADDED),
                                            );
                                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                if ui.small_button("Dismiss").clicked() {
                                                    clear_dry = true;
                                                }
                                            });
                                        });
                                        ScrollArea::vertical()
                                            .id_salt("p4_vp_dry_run_scroll")
                                            .max_height(72.0)
                                            .show(ui, |ui| {
                                                for l in &app.p4_dry_run_lines {
                                                    ui.add(
                                                        egui::Label::new(
                                                            RichText::new(l)
                                                                .monospace()
                                                                .size(10.0)
                                                                .color(theme::TEXT),
                                                        )
                                                        .wrap(),
                                                    );
                                                }
                                            });
                                    });
                                if clear_dry {
                                    app.p4_dry_run_lines.clear();
                                }
                                ui.add_space(6.0);
                            }

                            if let Some(ref ai_note) = app.p4_ai_submit_note {
                                egui::Frame::new()
                                    .fill(theme::NAV_ACTIVE_BG)
                                    .stroke(egui::Stroke::new(1.0_f32, theme::ACCENT))
                                    .corner_radius(egui::CornerRadius::same(6))
                                    .inner_margin(egui::Margin::symmetric(10, 6))
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        ui.label(RichText::new(format!("AI Prepared: {ai_note}")).size(11.0).color(theme::ACCENT));
                                    });
                                ui.add_space(6.0);
                            }

                            let render_phases_panel = |ui: &mut egui::Ui, app: &mut VersioningApp, max_h: f32| {
                                let hdr = format!("[-] UPLOAD PHASES ({phase_count})");
                                if ui
                                    .add(egui::Label::new(RichText::new(hdr).size(10.0).color(theme::MUTED)).sense(egui::Sense::click()))
                                    .on_hover_text("Click to collapse Upload Phases panel")
                                    .clicked()
                                {
                                    app.p4_review_show_phases = false;
                                }
                                ui.add_space(4.0);
                                ScrollArea::vertical()
                                    .id_salt("p4_vp_phase_scroll")
                                    .max_height(max_h)
                                    .show(ui, |ui| {
                                        for b in &app.p4_cached_phases {
                                            let p_sel = app.p4_selected_phase_filter == Some(b.index);
                                            let p_eta = crate::vcs_p4::format_eta_hm(
                                                crate::vcs_p4::estimate_upload_secs(b.files.len(), b.total_bytes, 1, speed_mb_s),
                                            );
                                            let resp = egui::Frame::new()
                                                .fill(if p_sel { theme::NAV_ACTIVE_BG } else { theme::PANEL })
                                                .stroke(egui::Stroke::new(1.0_f32, if p_sel { theme::ACCENT } else { theme::BORDER }))
                                                .corner_radius(egui::CornerRadius::same(5))
                                                .inner_margin(egui::Margin::symmetric(8, 5))
                                                .show(ui, |ui| {
                                                    ui.set_width(ui.available_width());
                                                    ui.horizontal(|ui| {
                                                        ui.label(
                                                            RichText::new(format!("Phase {}/{}", b.index, b.total))
                                                                .monospace()
                                                                .strong()
                                                                .size(10.0)
                                                                .color(if p_sel { theme::ACCENT } else { theme::WARN }),
                                                        );
                                                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                            ui.label(RichText::new(format!("~{p_eta}")).monospace().size(9.5).color(theme::MUTED));
                                                            ui.label(RichText::new(crate::vcs_p4::format_size_bytes(b.total_bytes)).monospace().size(9.5).color(theme::ACCENT));
                                                        });
                                                    });
                                                    ui.horizontal(|ui| {
                                                        ui.add(egui::Label::new(RichText::new(&b.label).size(10.0).color(theme::TEXT)).truncate());
                                                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                            ui.label(
                                                                RichText::new(format!("{}f (+{} M{} -{})", b.files.len(), b.add_count, b.edit_count, b.delete_count))
                                                                    .monospace()
                                                                    .size(9.0)
                                                                    .color(theme::MUTED),
                                                            );
                                                        });
                                                    });
                                                })
                                                .response
                                                .interact(egui::Sense::click());
                                            if resp.clicked() {
                                                app.p4_selected_phase_filter = if p_sel { None } else { Some(b.index) };
                                            }
                                        }
                                    });
                            };

                            let use_side_by_side = app.p4_review_show_phases && ui.available_width() >= 660.0;
                            let mut sbs_right_rect: Option<egui::Rect> = None;
                            if use_side_by_side {
                                let (left_rect, right_rect) = workspace_shell::render_split_pane(
                                    ui,
                                    "p4_vp_phases_files_split",
                                    &mut app.p4_review_split_ratio,
                                    220.0,
                                );
                                let mut lui = ui.new_child(
                                    UiBuilder::new().max_rect(left_rect.shrink2(Vec2::new(6.0, 4.0))),
                                );
                                let lh = (lui.available_height() - 22.0).max(80.0);
                                render_phases_panel(&mut lui, app, lh);
                                sbs_right_rect = Some(right_rect);
                            } else if !app.p4_review_show_phases {
                                if ui
                                    .add(egui::Label::new(RichText::new(format!("[+] UPLOAD PHASES ({phase_count})")).size(10.0).color(theme::MUTED)).sense(egui::Sense::click()))
                                    .clicked()
                                {
                                    app.p4_review_show_phases = true;
                                }
                                ui.add_space(4.0);
                            } else {
                                render_phases_panel(ui, app, app.p4_review_phases_h);
                                workspace_shell::render_horizontal_splitter(
                                    ui,
                                    "p4_vp_phases_split",
                                    &mut app.p4_review_phases_h,
                                    44.0,
                                    320.0,
                                    false,
                                    96.0,
                                );
                                ui.add_space(6.0);
                            }

                            let mut right_child_ui;
                            let ui: &mut egui::Ui = if let Some(rr) = sbs_right_rect {
                                right_child_ui = ui.new_child(
                                    UiBuilder::new().max_rect(rr.shrink2(Vec2::new(8.0, 4.0))),
                                );
                                &mut right_child_ui
                            } else {
                                ui
                            };

                            // Modular scope pills (same component as main P4 & Local Compare panels)
                            let review_scope_pills = app.p4_review_scope_pills.clone();
                            workspace_shell::render_scope_pills(ui, &mut app.p4_review_scope, &review_scope_pills);
                            ui.add_space(4.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = Vec2::new(5.0, 4.0);
                                ui.add_sized(
                                    Vec2::new(200.0, 22.0),
                                    egui::TextEdit::singleline(&mut app.p4_submit_filter).hint_text("Filter files..."),
                                );
                                workspace_shell::render_status_filter_pills(
                                    ui,
                                    &mut app.p4_review_status_filter,
                                    (edit_cnt, add_cnt, del_cnt, total_guards_cnt),
                                );
                                if icons::button(
                                    ui,
                                    Icon::Code,
                                    Vec2::splat(22.0),
                                    app.p4_review_code_only,
                                    false,
                                    "Code files only",
                                )
                                .clicked()
                                {
                                    app.p4_review_code_only = !app.p4_review_code_only;
                                }
                                let warn_act = app.p4_submit_filter_mode == 1;
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new("Warn")
                                                .size(10.0)
                                                .color(if warn_act { theme::WARN } else { theme::MUTED }),
                                        )
                                        .fill(if warn_act {
                                            Color32::from_rgba_unmultiplied(251, 191, 36, 36)
                                        } else {
                                            theme::PANEL
                                        })
                                        .stroke(egui::Stroke::new(
                                            1.0_f32,
                                            if warn_act { theme::WARN } else { theme::BORDER },
                                        ))
                                        .corner_radius(egui::CornerRadius::same(4))
                                        .min_size(Vec2::new(0.0, 22.0)),
                                    )
                                    .on_hover_text("Show only >10MB or blocked files")
                                    .clicked()
                                {
                                    app.p4_submit_filter_mode = if warn_act { 0 } else { 1 };
                                }
                                if let Some(pf) = app.p4_selected_phase_filter {
                                    if ui.small_button(format!("Phase {pf} ×")).clicked() {
                                        app.p4_selected_phase_filter = None;
                                    }
                                }
                            });
                            ui.add_space(6.0);
                            let filt_q = app.p4_submit_filter.trim().to_ascii_lowercase();
                            let mut toggle_sel: Option<(String, bool)> = None;
                            let mut pick_diff: Option<String> = None;
                            let mut ext_diff: Option<(String, crate::editors::DetectedEditor)> = None;
                            let ws_prefix = app.p4_config.workspace_dir.trim().replace('\\', "/").to_ascii_lowercase();
                            let active_diff_path = app.p4_review_diff_file.clone();
                            let list_h = if active_diff_path.is_some() {
                                let max_diff = (ui.available_height() - 120.0).max(90.0);
                                app.p4_review_diff_h = app.p4_review_diff_h.clamp(80.0, max_diff);
                                (ui.available_height() - app.p4_review_diff_h - 46.0).max(80.0)
                            } else {
                                (ui.available_height() - 6.0).max(80.0)
                            };
                            let guards = &app.p4_preview_items;
                            let filt_idx = &app.p4_preview_filtered_indices;
                            ScrollArea::vertical()
                                .id_salt("p4_vp_files_scroll")
                                .max_height(list_h)
                                .show_rows(ui, 40.0, filt_idx.len().max(1), |ui, range| {
                                    if app.p4_preview_loading {
                                        ui.horizontal(|ui| {
                                            ui.add(egui::Spinner::new().size(14.0).color(theme::ACCENT));
                                            ui.label(
                                                RichText::new("Calculating exact file sizes & phases across workspace...")
                                                    .size(11.0)
                                                    .color(theme::ACCENT),
                                            );
                                        });
                                        return;
                                    }
                                    if filt_idx.is_empty() {
                                        ui.label(RichText::new("No matching files.").size(10.5).color(theme::MUTED));
                                        return;
                                    }
                                    for row_i in range {
                                        let Some(&g_idx) = filt_idx.get(row_i) else { continue; };
                                        let g = &guards[g_idx];
                                        let mut checked = app.p4_submit_selected.contains(&g.depot_path);
                                        let is_diff_sel = active_diff_path.as_deref() == Some(g.depot_path.as_str());
                                        let disp_path = {
                                            let norm = g.depot_path.replace('\\', "/");
                                            if !ws_prefix.is_empty() && norm.to_ascii_lowercase().starts_with(&ws_prefix) {
                                                norm[ws_prefix.len()..].trim_start_matches('/').to_string()
                                            } else {
                                                norm
                                            }
                                        };
                                        let (folder_part, file_part) = match disp_path.rsplit_once('/') {
                                            Some((f, name)) => (f, name),
                                            None => ("", disp_path.as_str()),
                                        };
                                        let (rrect, row_resp) = ui.allocate_exact_size(
                                            Vec2::new(ui.available_width(), 40.0),
                                            egui::Sense::click(),
                                        );
                                        workspace_shell::paint_floating_table_row(
                                            ui,
                                            rrect,
                                            is_diff_sel,
                                            row_resp.hovered(),
                                        );
                                        let mut rui = ui.new_child(
                                            UiBuilder::new().max_rect(rrect.shrink2(Vec2::new(8.0, 4.0))),
                                        );
                                        rui.horizontal_centered(|ui| {
                                            if ui.checkbox(&mut checked, "").changed() {
                                                toggle_sel = Some((g.depot_path.clone(), checked));
                                            }
                                            let col = match g.level {
                                                crate::vcs_p4::UploadGuardLevel::HardBlock => theme::ERROR,
                                                crate::vcs_p4::UploadGuardLevel::WarnLarge => theme::WARN,
                                                crate::vcs_p4::UploadGuardLevel::Safe if is_diff_sel => theme::ACCENT,
                                                crate::vcs_p4::UploadGuardLevel::Safe => theme::TEXT,
                                            };
                                            let dot_col = match g.action.as_str() {
                                                "add" => theme::ADDED,
                                                "delete" => theme::ERROR,
                                                _ => theme::MODIFIED,
                                            };
                                            let (drect, _) = ui.allocate_exact_size(Vec2::splat(8.0), egui::Sense::hover());
                                            ui.painter().circle_filled(drect.center(), 3.5, dot_col);
                                            ui.vertical(|ui| {
                                                ui.spacing_mut().item_spacing.y = 0.0;
                                                ui.add(
                                                    egui::Label::new(
                                                        RichText::new(file_part).strong().size(11.0).color(col),
                                                    )
                                                    .truncate(),
                                                );
                                                let sub = if folder_part.is_empty() {
                                                    g.action.clone()
                                                } else {
                                                    format!("{}  •  {}", g.action, folder_part)
                                                };
                                                ui.add(
                                                    egui::Label::new(
                                                        RichText::new(sub).monospace().size(9.5).color(theme::MUTED),
                                                    )
                                                    .truncate(),
                                                );
                                            });
                                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                let more_btn = ui
                                                    .add(
                                                        egui::Button::new(RichText::new("•••").size(10.0).color(theme::MUTED))
                                                            .fill(theme::SIDEBAR)
                                                            .stroke(egui::Stroke::new(1.0_f32, theme::BORDER))
                                                            .corner_radius(egui::CornerRadius::same(12))
                                                            .min_size(Vec2::splat(24.0)),
                                                    )
                                                    .on_hover_text("Actions: inline diff, external editor diff, reveal, copy path");
                                                let dp_m = g.depot_path.clone();
                                                let lp_m = g.local_path.clone();
                                                more_btn.context_menu(|ui| {
                                                    if ui.button("View Inline Diff").clicked() {
                                                        pick_diff = Some(dp_m.clone());
                                                        ui.close_menu();
                                                    }
                                                    ui.separator();
                                                    for ed in crate::editors::detected_editors().iter().filter(|e| e.supports_diff) {
                                                        if ui.button(format!("Diff in {}", ed.name)).clicked() {
                                                            ext_diff = Some((dp_m.clone(), ed.clone()));
                                                            ui.close_menu();
                                                        }
                                                    }
                                                    ui.separator();
                                                    if let Some(ref lp) = lp_m {
                                                        if ui.button("Reveal in Explorer").clicked() {
                                                            crate::editors::reveal_in_explorer(lp);
                                                            ui.close_menu();
                                                        }
                                                    }
                                                    if ui.button("Copy Path").clicked() {
                                                        ui.ctx().copy_text(dp_m.clone());
                                                        ui.close_menu();
                                                    }
                                                });
                                                ui.label(
                                                    RichText::new(crate::vcs_p4::format_size_bytes(g.size_bytes))
                                                        .monospace()
                                                        .size(10.5)
                                                        .color(theme::MUTED),
                                                );
                                                if !g.reason.is_empty() {
                                                    ui.label(RichText::new(&g.reason).size(9.5).color(col));
                                                }
                                            });
                                        });
                                        if row_resp
                                            .clone()
                                            .on_hover_text("Click for inline diff • Right-click for external editor diff")
                                            .clicked()
                                        {
                                            pick_diff = Some(g.depot_path.clone());
                                        }
                                        let dp_ctx = g.depot_path.clone();
                                        let lp_ctx = g.local_path.clone();
                                        row_resp.context_menu(|ui| {
                                            if ui.button("View Inline Diff").clicked() {
                                                pick_diff = Some(dp_ctx.clone());
                                                ui.close_menu();
                                            }
                                            ui.separator();
                                            for ed in crate::editors::detected_editors().iter().filter(|e| e.supports_diff) {
                                                if ui.button(format!("Diff in {}", ed.name)).clicked() {
                                                    ext_diff = Some((dp_ctx.clone(), ed.clone()));
                                                    ui.close_menu();
                                                }
                                            }
                                            ui.separator();
                                            if let Some(ref lp) = lp_ctx {
                                                if ui.button("Reveal in Explorer").clicked() {
                                                    crate::editors::reveal_in_explorer(lp);
                                                    ui.close_menu();
                                                }
                                            }
                                            if ui.button("Copy Path").clicked() {
                                                ui.ctx().copy_text(dp_ctx.clone());
                                                ui.close_menu();
                                            }
                                        });
                                    }
                                });
                            if let Some((p, ed)) = ext_diff {
                                app.open_p4_external_diff(p, ed);
                            }
                            if let Some((p, on)) = toggle_sel {
                                if on {
                                    app.p4_submit_selected.insert(p);
                                } else {
                                    app.p4_submit_selected.remove(&p);
                                }
                                app.p4_preview_rev = app.p4_preview_rev.wrapping_add(1);
                            }
                            if let Some(p) = pick_diff {
                                app.p4_review_diff_file = Some(p.clone());
                                app.load_p4_diff(p);
                            }
                            if let Some(ref diff_path) = app.p4_review_diff_file.clone() {
                                workspace_shell::render_horizontal_splitter(
                                    ui,
                                    "p4_vp_diff_split",
                                    &mut app.p4_review_diff_h,
                                    80.0,
                                    440.0,
                                    true,
                                    180.0,
                                );
                                let mut close_diff = false;
                                egui::Frame::new()
                                    .fill(Color32::from_rgb(0x0b, 0x0d, 0x11))
                                    .stroke(egui::Stroke::new(1.0_f32, theme::BORDER))
                                    .corner_radius(egui::CornerRadius::same(6))
                                    .inner_margin(egui::Margin::symmetric(8, 6))
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        ui.horizontal(|ui| {
                                            ui.label(RichText::new("Diff:").strong().size(10.5).color(theme::ACCENT));
                                            ui.add(
                                                egui::Label::new(RichText::new(diff_path).monospace().size(10.0).color(theme::TEXT))
                                                    .truncate(),
                                            );
                                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                if ui.small_button("Close ×").clicked() {
                                                    close_diff = true;
                                                }
                                            });
                                        });
                                        ui.separator();
                                        let diff_h = (app.p4_review_diff_h - 32.0).max(60.0);
                                        ScrollArea::both()
                                            .id_salt("p4_vp_inline_diff_scroll")
                                            .max_height(diff_h)
                                            .auto_shrink([false, false])
                                            .show(ui, |ui| {
                                                if app.p4_diff_busy {
                                                    ui.horizontal(|ui| {
                                                        ui.add(egui::Spinner::new().size(12.0).color(theme::ACCENT));
                                                        ui.label(RichText::new("Loading diff...").size(10.5).color(theme::MUTED));
                                                    });
                                                } else if let Some(ref err) = app.p4_diff_error {
                                                    ui.label(RichText::new(err).monospace().size(10.0).color(theme::ERROR));
                                                } else if let Some(ref diff) = app.p4_file_diff {
                                                    if diff.is_binary {
                                                        ui.label(RichText::new("Binary file — content diff not available.").size(10.5).color(theme::WARN));
                                                    } else if diff.unified.trim().is_empty() {
                                                        ui.label(RichText::new("No text differences.").size(10.5).color(theme::MUTED));
                                                    } else {
                                                        for ln in diff.unified.lines().take(400) {
                                                            let col = if ln.starts_with("@@") {
                                                                theme::ACCENT
                                                            } else if ln.starts_with('+') && !ln.starts_with("+++") {
                                                                theme::ADDED
                                                            } else if ln.starts_with('-') && !ln.starts_with("---") {
                                                                theme::ERROR
                                                            } else {
                                                                theme::MUTED
                                                            };
                                                            ui.label(
                                                                RichText::new(ln)
                                                                    .monospace()
                                                                    .size(10.0)
                                                                    .color(col),
                                                            );
                                                        }
                                                    }
                                                } else {
                                                    ui.label(RichText::new("Click a file above to inspect its diff.").size(10.5).color(theme::MUTED));
                                                }
                                            });
                                    });
                                if close_diff {
                                    app.p4_review_diff_file = None;
                                }
                            }
                        } else {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("Commit Description (required)").strong().size(11.5).color(theme::TEXT));
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if ui
                                        .add_enabled(
                                            selected_cnt > 0,
                                            egui::Button::new(RichText::new("Auto-Generate").size(10.5).color(theme::ACCENT))
                                                .fill(theme::BTN)
                                                .stroke(egui::Stroke::new(1.0_f32, theme::BORDER))
                                                .corner_radius(egui::CornerRadius::same(4)),
                                        )
                                        .on_hover_text("Generate structured description from selected files (no AI required)")
                                        .clicked()
                                    {
                                        let sel: Vec<&crate::vcs_p4::UploadGuardItem> = app
                                            .p4_preview_items
                                            .iter()
                                            .filter(|g| app.p4_submit_selected.contains(&g.depot_path))
                                            .collect();
                                        app.p4_submit_desc = crate::vcs_p4::generate_upload_description(&sel, &app.p4_cached_phases);
                                    }
                                });
                            });
                            ui.add_space(4.0);
                            ui.add(
                                egui::TextEdit::multiline(&mut app.p4_submit_desc)
                                    .hint_text("Describe your changes...")
                                    .desired_rows(9)
                                    .desired_width(f32::INFINITY),
                            );
                            if has_sel_large {
                                ui.add_space(6.0);
                                ui.checkbox(&mut app.p4_submit_allow_large, "Confirm uploading selected file(s) > 10 MB");
                            }
                            ui.add_space(10.0);
                            egui::Frame::new()
                                .fill(Color32::from_rgba_unmultiplied(251, 191, 36, 24))
                                .stroke(egui::Stroke::new(1.0_f32, theme::WARN))
                                .corner_radius(egui::CornerRadius::same(6))
                                .inner_margin(egui::Margin::symmetric(12, 10))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.label(
                                        RichText::new(format!(
                                            "Pre-Submit Warning: {} file(s) ({}) across {} phase(s) (est. {}) will be submitted to {}.",
                                            selected_cnt,
                                            crate::vcs_p4::format_size_bytes(total_upload_bytes),
                                            phase_count,
                                            total_eta_human,
                                            stream_lbl
                                        ))
                                        .size(11.0)
                                        .color(theme::WARN),
                                    );
                                    ui.add_space(4.0);
                                    ui.checkbox(&mut app.p4_submit_confirmed_warning, "I have reviewed the phases and file list and am ready to Submit");
                                });
                        }
                    });
            },
        );
}
