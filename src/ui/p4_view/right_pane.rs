use super::*;

pub(super) fn render_p4_right_pane(
    app: &mut VersioningApp,
    parent_ui: &mut egui::Ui,
    rect: egui::Rect,
    visible_paths: &[String],
    visible_items: &[&P4RowItem],
) {
    let mut child = parent_ui.new_child(UiBuilder::new().max_rect(rect));
    child.set_clip_rect(rect);
    let ui = &mut child;

    if app.p4_tab == P4SubTab::Depot {
        let is_dir_sel = app
            .p4_depot_selected_node
            .as_ref()
            .map(|(_, is_dir)| *is_dir)
            .unwrap_or(true);
        if is_dir_sel {
            depot_tree::render_p4_depot_inspector(app, ui);
            return;
        }
    }

    if app.p4_diff_busy {
        ui.centered_and_justified(|ui| {
            ui.add(egui::Spinner::new().color(theme::ACCENT));
        });
        return;
    }
    if let Some(ref err) = app.p4_diff_error {
        ui.label(RichText::new(err).monospace().size(12.0).color(theme::ERROR));
        return;
    }
    let Some(ref diff) = app.p4_file_diff else {
        let ws_root = app.p4_config.workspace_dir.trim().to_string();
        let ws_path = std::path::PathBuf::from(&ws_root);
        let active_rel = app.p4_folder_drill_path.as_ref().map(|d| {
            d.strip_prefix(&ws_path)
                .map(|r| r.to_string_lossy().replace('\\', "/"))
                .unwrap_or_else(|_| d.to_string_lossy().replace('\\', "/"))
        });
        let stream_lbl = app
            .p4_snapshot
            .as_ref()
            .and_then(|s| s.info.get("Client stream").cloned())
            .unwrap_or_else(|| "Perforce Workspace".to_string());
        let title_lbl = active_rel.clone().unwrap_or_else(|| stream_lbl.clone());
        let (mod_cnt, add_cnt, del_cnt, total_cnt) = app.p4_counts;
        let show_sizes = app.show_file_sizes;
        let mut clicked_file: Option<String> = None;

        egui::Frame::new()
            .fill(theme::PANEL)
            .stroke(egui::Stroke::new(1.0_f32, theme::BORDER))
            .inner_margin(egui::Margin::symmetric(12, 7))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 5.0;
                        if icons::button(ui, Icon::Code, Vec2::splat(22.0), app.p4_code_only, false, "Code only").clicked() {
                            app.p4_code_only = !app.p4_code_only;
                        }
                        for (f, label, col) in [
                            (CompareFilter::Changed, format!("All {total_cnt}"), theme::ACCENT),
                            (CompareFilter::OnlyLeft, format!("-{del_cnt}"), theme::ERROR),
                            (CompareFilter::OnlyRight, format!("+{add_cnt}"), theme::ADDED),
                            (CompareFilter::Modified, format!("M {mod_cnt}"), theme::MODIFIED),
                        ] {
                            let act = app.p4_status_filter == f;
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new(label)
                                            .monospace()
                                            .size(10.0)
                                            .color(if act { col } else { theme::MUTED }),
                                    )
                                    .fill(if act {
                                        Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 36)
                                    } else {
                                        theme::SIDEBAR
                                    })
                                    .stroke(egui::Stroke::new(1.0_f32, if act { col } else { theme::BORDER }))
                                    .corner_radius(egui::CornerRadius::same(4))
                                    .min_size(Vec2::new(0.0, 22.0)),
                                )
                                .clicked()
                            {
                                app.p4_status_filter = f;
                                app.p4_cache_dirty = true;
                            }
                        }
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            let (ir, _) = ui.allocate_exact_size(Vec2::splat(14.0), egui::Sense::hover());
                            icons::paint(ui.painter(), ir, Icon::FolderOpen, theme::ACCENT);
                            ui.add(
                                egui::Label::new(RichText::new(&title_lbl).strong().size(12.5).color(theme::TEXT))
                                    .truncate(),
                            );
                            ui.label(
                                RichText::new(format!("{} files", visible_items.len()))
                                    .monospace()
                                    .size(10.5)
                                    .color(theme::MUTED),
                            );
                        });
                    });
                });
            });

        let body_top = ui.cursor().top();
        let body_rect = egui::Rect::from_min_max(
            egui::Pos2::new(rect.min.x, body_top),
            rect.max,
        );
        let mut bui = ui.new_child(UiBuilder::new().max_rect(body_rect));
        bui.set_clip_rect(body_rect);

        if visible_items.is_empty() {
            bui.centered_and_justified(|ui| {
                ui.label(
                    RichText::new("No changed files in this folder")
                        .size(12.0)
                        .color(theme::MUTED),
                );
            });
        } else {
            let row_h = 34.0;
            bui.spacing_mut().item_spacing.y = 0.0;
            ScrollArea::vertical()
                .id_salt("p4_right_folder_files")
                .auto_shrink([false, false])
                .show_rows(&mut bui, row_h, visible_items.len(), |ui, range| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    for idx in range {
                        let it = visible_items[idx];
                        let (rrect, resp) = ui.allocate_exact_size(
                            Vec2::new(ui.available_width(), row_h),
                            egui::Sense::click(),
                        );
                        if resp.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            ui.painter().rect_filled(rrect, egui::CornerRadius::ZERO, Color32::from_rgb(0x18, 0x1E, 0x26));
                        }
                        ui.painter().line_segment(
                            [
                                egui::Pos2::new(rrect.left(), rrect.bottom() - 0.5),
                                egui::Pos2::new(rrect.right(), rrect.bottom() - 0.5),
                            ],
                            egui::Stroke::new(0.5_f32, theme::BORDER),
                        );

                        let b_rect = egui::Rect::from_center_size(
                            egui::Pos2::new(rrect.left() + 20.0, rrect.center().y),
                            Vec2::splat(16.0),
                        );
                        ui.painter().rect_filled(
                            b_rect,
                            egui::CornerRadius::same(3),
                            Color32::from_rgba_unmultiplied(it.col.r(), it.col.g(), it.col.b(), 36),
                        );
                        ui.painter().text(
                            b_rect.center(),
                            egui::Align2::CENTER_CENTER,
                            it.tag,
                            egui::FontId::monospace(10.5),
                            it.col,
                        );

                        let (dir, name) = it.rel_path.rsplit_once('/').unwrap_or(("(root)", it.rel_path.as_str()));
                        let right_pad = if show_sizes { 82.0 } else { 12.0 };
                        let tr = egui::Rect::from_min_max(
                            egui::Pos2::new(rrect.left() + 36.0, rrect.top()),
                            egui::Pos2::new((rrect.right() - right_pad).max(rrect.left() + 80.0), rrect.bottom()),
                        );
                        let cp = ui.painter().with_clip_rect(tr);
                        cp.text(
                            egui::Pos2::new(tr.left(), tr.top() + 11.0),
                            egui::Align2::LEFT_CENTER,
                            name,
                            egui::FontId::proportional(12.0),
                            theme::TEXT,
                        );
                        cp.text(
                            egui::Pos2::new(tr.left(), tr.top() + 24.0),
                            egui::Align2::LEFT_CENTER,
                            dir,
                            egui::FontId::monospace(10.0),
                            theme::MUTED,
                        );

                        if show_sizes {
                            if let Some(sz) = resolve_p4_local_size(&ws_root, &it.full_path, &it.rel_path, &mut app.p4_file_size_cache) {
                                let scol = if sz >= 100 * 1024 * 1024 {
                                    theme::ERROR
                                } else if sz >= 10 * 1024 * 1024 {
                                    theme::WARN
                                } else {
                                    theme::MUTED
                                };
                                ui.painter().text(
                                    egui::Pos2::new(rrect.right() - 12.0, rrect.center().y),
                                    egui::Align2::RIGHT_CENTER,
                                    crate::vcs_p4::format_size_bytes(sz),
                                    egui::FontId::monospace(10.5),
                                    scol,
                                );
                            }
                        }

                        if resp.on_hover_text(&it.full_path).clicked() {
                            clicked_file = Some(it.full_path.clone());
                        }
                    }
                });
        }

        if let Some(fp) = clicked_file {
            app.load_p4_diff(fp);
        }
        return;
    };

    let rel = diff.rel_path.clone();
    let unified = diff.unified.clone();
    let is_rev = app.reviewed_files.contains(&rel);
    let cur_pos = app
        .selected_p4_file
        .as_deref()
        .and_then(|s| visible_paths.iter().position(|p| p == s));
    let mut toggle_rev = false;
    let mut step_delta: isize = 0;

    let hdr_w = (rect.width() - 24.0).max(160.0);
    egui::Frame::new()
        .fill(theme::PANEL)
        .stroke(egui::Stroke::new(1.0_f32, theme::BORDER))
        .inner_margin(egui::Margin::symmetric(12, 6))
        .show(ui, |ui| {
            ui.set_width(hdr_w);
            ui.set_max_width(hdr_w);
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    if icons::button(ui, Icon::Copy, Vec2::splat(22.0), false, false, "Copy diff").clicked() && !unified.is_empty() {
                        ui.ctx().copy_text(unified.clone());
                    }
                    crate::editors::primary_editor_button(ui, None, Some(Path::new(&rel)));
                    if icons::button(ui, Icon::Unified, Vec2::splat(22.0), app.diff_mode == DiffMode::Unified, false, "Unified").clicked() {
                        app.diff_mode = DiffMode::Unified;
                    }
                    if icons::button(ui, Icon::SideBySide, Vec2::splat(22.0), app.diff_mode == DiffMode::SideBySide, false, "Split").clicked() {
                        app.diff_mode = DiffMode::SideBySide;
                    }
                    if app.diff_mode == DiffMode::SideBySide && !diff.is_binary && icons::button(ui, Icon::Hunk, Vec2::splat(22.0), app.diff_hunks_only, false, "Hunks / Full").clicked() {
                        app.diff_hunks_only = !app.diff_hunks_only;
                    }
                    ui.separator();
                    if let Some(pos) = cur_pos {
                        if icons::button(ui, Icon::Next, Vec2::splat(22.0), false, false, "Next (Down)").clicked() {
                            step_delta = 1;
                        }
                        if icons::button(ui, Icon::Prev, Vec2::splat(22.0), false, false, "Prev (Up)").clicked() {
                            step_delta = -1;
                        }
                        ui.label(RichText::new(format!("{}/{}", pos + 1, visible_paths.len())).monospace().size(10.5).color(theme::MUTED));
                    }
                    if icons::button(
                        ui,
                        Icon::Check,
                        Vec2::splat(22.0),
                        is_rev,
                        false,
                        if is_rev { "Reviewed" } else { "Mark reviewed" },
                    )
                    .clicked()
                    {
                        toggle_rev = true;
                    }
                    if !diff.is_binary {
                        ui.label(RichText::new(format!("-{}", diff.removed_lines)).monospace().size(11.0).color(theme::ERROR));
                        ui.label(RichText::new(format!("+{}", diff.added_lines)).monospace().size(11.0).color(theme::ADDED));
                    }
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.add(
                            egui::Label::new(RichText::new(&rel).monospace().strong().size(12.0).color(theme::TEXT))
                                .truncate(),
                        )
                        .on_hover_text(&rel)
                        .context_menu(|ui| {
                            crate::editors::show_file_context_menu(ui, None, Some(Path::new(&rel)), &rel, None);
                        });
                    });
                });
            });
        });

    if toggle_rev {
        if !app.reviewed_files.remove(&rel) {
            app.reviewed_files.insert(rel.clone());
        }
    }
    if step_delta != 0 {
        if let Some(pos) = cur_pos {
            let next = (pos as isize + step_delta).clamp(0, (visible_paths.len() - 1) as isize) as usize;
            let p = visible_paths[next].clone();
            app.p4_scroll_to_selected = true;
            app.load_p4_diff(p);
            return;
        }
    }

    // File Meta & Right Sub-View Strip (Diff | History | Blame + DEV quick actions)
    let mut pick_hist_rev: Option<usize> = None;
    let mut load_blame = false;
    let mut open_edit_path: Option<std::path::PathBuf> = None;
    let mut dev_edit_cur = false;
    let mut dev_revert_cur = false;

    egui::Frame::new()
        .fill(theme::SIDEBAR)
        .stroke(egui::Stroke::new(1.0_f32, theme::BORDER))
        .inner_margin(egui::Margin::symmetric(12, 4))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(6.0, 2.0);
                for (rtab, label) in [
                    (P4RightTab::Diff, "Diff".to_string()),
                    (P4RightTab::Edit, "Edit".to_string()),
                    (P4RightTab::History, format!("History ({})", app.p4_file_history.len())),
                    (P4RightTab::Blame, "Blame".to_string()),
                ] {
                    let act = app.p4_right_tab == rtab;
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new(label)
                                    .size(10.5)
                                    .color(if act { theme::ACCENT } else { theme::MUTED }),
                            )
                            .fill(if act { theme::MODIFIED_BG } else { theme::PANEL })
                            .stroke(egui::Stroke::new(1.0_f32, if act { theme::ACCENT } else { theme::BORDER }))
                            .corner_radius(egui::CornerRadius::same(4))
                            .min_size(Vec2::new(0.0, 19.0)),
                        )
                        .clicked()
                    {
                        app.p4_right_tab = rtab;
                        if rtab == P4RightTab::Blame && app.p4_file_annotate.is_empty() && !app.p4_annotate_busy {
                            load_blame = true;
                        } else if rtab == P4RightTab::Edit {
                            let local_p = if Path::new(&rel).is_file() {
                                std::path::PathBuf::from(&rel)
                            } else if let Some(after) = rel.strip_prefix("//") {
                                let mut parts = after.splitn(3, '/');
                                let _ = parts.next();
                                let _ = parts.next();
                                let r = parts.next().unwrap_or(after);
                                Path::new(app.p4_config.workspace_dir.trim()).join(r)
                            } else {
                                std::path::PathBuf::from(&rel)
                            };
                            if app.inline_edit_path.as_ref() != Some(&local_p) {
                                open_edit_path = Some(local_p);
                            }
                        }
                    }
                }
                if let Some(ref meta) = app.p4_file_meta {
                    ui.separator();
                    let rev_col = if meta.have_rev < meta.head_rev {
                        theme::WARN
                    } else {
                        theme::MUTED
                    };
                    ui.label(
                        RichText::new(format!("#{}/#{}", meta.have_rev, meta.head_rev))
                            .monospace()
                            .size(10.5)
                            .color(rev_col),
                    );
                    if meta.have_rev < meta.head_rev {
                        theme::badge(ui, "Out of date", theme::WARN, Color32::from_rgba_unmultiplied(251, 191, 36, 36));
                    }
                    if !meta.head_change.is_empty() {
                        ui.label(
                            RichText::new(format!("CL#{}", meta.head_change))
                                .monospace()
                                .size(10.5)
                                .color(theme::TEXT),
                        );
                    }
                    if !meta.other_lock.is_empty() {
                        theme::badge(
                            ui,
                            &format!("LOCKED: {}", meta.other_lock.join(", ")),
                            theme::ERROR,
                            theme::ERROR_BG,
                        );
                    } else if !meta.other_open.is_empty() {
                        theme::badge(
                            ui,
                            &format!("Active: {}", meta.other_open.join(", ")),
                            theme::WARN,
                            Color32::from_rgba_unmultiplied(251, 191, 36, 36),
                        );
                    }
                } else if let Some(last) = app.p4_file_history.first() {
                    ui.separator();
                    ui.label(
                        RichText::new(format!("Last: {} CL#{} ({})", last.user_client, last.change, last.date))
                            .monospace()
                            .size(10.0)
                            .color(theme::MUTED),
                    );
                }
                if app.p4_dev_mode {
                    ui.separator();
                    if icons::button(ui, Icon::Edit, Vec2::splat(20.0), false, false, "p4 edit (Checkout)").clicked() {
                        dev_edit_cur = true;
                    }
                    if icons::button(ui, Icon::Swap, Vec2::splat(20.0), false, false, "p4 revert (with confirm)").clicked() {
                        dev_revert_cur = true;
                    }
                }
            });
        });

    let body_top = ui.cursor().top();
    let body_rect = egui::Rect::from_min_max(egui::Pos2::new(rect.min.x, body_top), rect.max);
    let mut bui = ui.new_child(UiBuilder::new().max_rect(body_rect));
    bui.set_clip_rect(body_rect);

    match app.p4_right_tab {
        P4RightTab::Diff => {
            let pending_y = app.pending_diff_scroll_y.take();
            let client_lbl = if app.p4_config.client.trim().is_empty() {
                "Workspace".to_string()
            } else {
                app.p4_config.client.trim().to_string()
            };
            let depot_sub = app
                .p4_file_meta
                .as_ref()
                .map(|m| format!("#{} / #{}", m.have_rev, m.head_rev))
                .unwrap_or_else(|| "#have".to_string());
            crate::ui::compare_view::render_diff_body_with_sources(
                &mut bui,
                diff,
                app.diff_mode,
                app.diff_hunks_only,
                rect.width(),
                pending_y,
                "DEPOT",
                "Depot",
                &depot_sub,
                "LOCAL",
                &client_lbl,
                app.p4_config.workspace_dir.trim(),
            );
        }
        P4RightTab::Edit => {
            let mut do_save = false;
            let mut do_reload = false;
            if app.p4_dev_mode && bui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::S)) {
                do_save = true;
            }
            egui::Frame::new()
                .fill(theme::SIDEBAR)
                .stroke(egui::Stroke::new(1.0_f32, theme::BORDER))
                .inner_margin(egui::Margin::symmetric(10, 4))
                .show(&mut bui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(6.0, 2.0);
                        if !app.p4_dev_mode {
                            theme::badge(ui, "RO — Switch to DEV mode at top bar to save", theme::WARN, Color32::from_rgba_unmultiplied(251, 191, 36, 36));
                        } else {
                            if icons::button(ui, Icon::Check, Vec2::splat(22.0), false, true, "Save (Ctrl+S)").clicked() {
                                do_save = true;
                            }
                            if icons::button(ui, Icon::Refresh, Vec2::splat(22.0), false, false, "Reload from disk").clicked() {
                                do_reload = true;
                            }
                            if app.inline_edit_readonly {
                                theme::badge(ui, "Read-only (auto p4 edit on Save)", theme::ACCENT, theme::MODIFIED_BG);
                            }
                            if app.inline_edit_dirty {
                                theme::badge(ui, "Unsaved", theme::WARN, Color32::from_rgba_unmultiplied(251, 191, 36, 36));
                            }
                        }
                        if let Some(ref err) = app.inline_edit_error {
                            ui.label(RichText::new(err).size(10.5).color(theme::ERROR));
                        }
                    });
                });
            ScrollArea::both()
                .id_salt("p4_inline_code_editor")
                .auto_shrink([false, false])
                .show(&mut bui, |ui| {
                    let avail = ui.available_size().max(Vec2::new(200.0, 200.0));
                    let resp = ui.add_enabled(
                        app.p4_dev_mode,
                        egui::TextEdit::multiline(&mut app.inline_edit_buf)
                            .code_editor()
                            .lock_focus(true)
                            .font(egui::FontId::monospace(12.0))
                            .desired_width(avail.x)
                            .desired_rows(30),
                    );
                    if resp.changed() {
                        app.inline_edit_dirty = true;
                    }
                });
            if do_save {
                app.save_inline_editor(true);
            } else if do_reload {
                if let Some(p) = app.inline_edit_path.clone() {
                    app.open_inline_editor(p);
                }
            }
        }
        P4RightTab::History => {
            if app.p4_file_history.is_empty() {
                bui.centered_and_justified(|ui| {
                    ui.label(RichText::new("No file history loaded").color(theme::MUTED));
                });
            } else {
                ScrollArea::vertical()
                    .id_salt("p4_file_history_scroll")
                    .auto_shrink([false, false])
                    .show(&mut bui, |ui| {
                        for h in &app.p4_file_history {
                            let resp = ui.selectable_label(
                                false,
                                RichText::new(format!(
                                    "#{}  CL#{}  {}  {}  {} — {}",
                                    h.rev, h.change, h.action, h.date, h.user_client, h.description
                                ))
                                .monospace()
                                .size(11.0),
                            );
                            if resp.clicked() {
                                pick_hist_rev = Some(h.rev);
                            }
                        }
                    });
            }
        }
        P4RightTab::Blame => {
            if app.p4_annotate_busy {
                bui.centered_and_justified(|ui| {
                    ui.add(egui::Spinner::new().color(theme::ACCENT));
                });
            } else if app.p4_file_annotate.is_empty() {
                bui.centered_and_justified(|ui| {
                    ui.label(RichText::new("No blame data").color(theme::MUTED));
                });
            } else {
                ScrollArea::both()
                    .id_salt("p4_blame_scroll")
                    .auto_shrink([false, false])
                    .show(&mut bui, |ui| {
                        for l in &app.p4_file_annotate {
                            ui.label(
                                RichText::new(format!(
                                    "{:>7}  {:<16} {:>4} | {}",
                                    l.change, l.user, l.line_no, l.text
                                ))
                                .monospace()
                                .size(11.0)
                                .color(theme::TEXT),
                            );
                        }
                    });
            }
        }
    }

    if load_blame {
        app.load_p4_annotate(rel.clone());
    }
    if let Some(lp) = open_edit_path {
        app.open_inline_editor(lp);
    }
    if dev_edit_cur {
        let lower = rel.to_ascii_lowercase();
        let is_binary_asset = lower.ends_with(".uasset") || lower.ends_with(".umap");
        let lockers: Vec<String> = app
            .p4_file_meta
            .as_ref()
            .map(|m| {
                if !m.other_lock.is_empty() {
                    m.other_lock.clone()
                } else {
                    m.other_open.clone()
                }
            })
            .unwrap_or_default();
        if is_binary_asset && !lockers.is_empty() {
            app.p4_confirm = Some(P4ConfirmAction::LockedBinaryEdit {
                path: rel.clone(),
                lockers,
            });
        } else {
            let target = rel.clone();
            app.run_p4_write(format!("p4 edit {target}"), move |cfg, dev| {
                crate::vcs_p4::p4_edit(&cfg, dev, &target)
            });
        }
    }
    if dev_revert_cur {
        app.p4_confirm = Some(P4ConfirmAction::Revert {
            path: rel.clone(),
            unchanged_only: false,
        });
    }
    if let Some(rev) = pick_hist_rev {
        app.load_p4_cl_file_diff(rel, rev);
    }
}

