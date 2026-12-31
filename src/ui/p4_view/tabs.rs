use super::*;

pub(super) fn render_p4_browser(app: &mut VersioningApp, bui: &mut egui::Ui) {
    if app.p4_browse_dir.trim().is_empty() {
        app.p4_browse_dir = app.p4_config.workspace_dir.clone();
    }
    let cur_dir = app.p4_browse_dir.clone();
    let mut next_dir: Option<String> = None;
    let mut clicked_file: Option<String> = None;

    bui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        if icons::button(ui, Icon::Up, Vec2::splat(22.0), false, false, "Parent folder").clicked() {
            if let Some(parent) = Path::new(&cur_dir).parent() {
                next_dir = Some(parent.to_string_lossy().to_string());
            }
        }
        ui.add(
            egui::Label::new(RichText::new(&cur_dir).monospace().size(10.5).color(theme::MUTED))
                .truncate(),
        );
    });
    bui.separator();

    let entries = win_walk::read_dir_sorted(
        Path::new(&cur_dir),
        &[".git", ".vs", "Intermediate", "Binaries", "Saved", "DerivedDataCache"],
    );
    let q = app.p4_files_search.trim().to_ascii_lowercase();
    let filtered: Vec<_> = entries
        .into_iter()
        .filter(|e| q.is_empty() || e.name_lower.contains(&q))
        .collect();

    bui.spacing_mut().item_spacing.y = 0.0;
    ScrollArea::vertical()
        .id_salt("p4_gh_browse")
        .auto_shrink([false, false])
        .show_rows(bui, 26.0, filtered.len(), |ui, range| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for idx in range {
                let e = &filtered[idx];
                let full_p = Path::new(&cur_dir).join(&e.name);
                let full_s = full_p.to_string_lossy().to_string();
                let is_sel = !e.is_dir && app.selected_p4_file.as_deref() == Some(full_s.as_str());
                let (rrect, resp) = ui.allocate_exact_size(
                    Vec2::new(ui.available_width(), 26.0),
                    egui::Sense::click(),
                );
                if resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                let bg = if is_sel {
                    Color32::from_rgba_unmultiplied(172, 209, 255, 58)
                } else if resp.hovered() {
                    Color32::from_rgba_unmultiplied(172, 209, 255, 28)
                } else {
                    Color32::TRANSPARENT
                };
                if bg != Color32::TRANSPARENT {
                    ui.painter().rect_filled(rrect, egui::CornerRadius::ZERO, bg);
                }
                let ir = egui::Rect::from_min_max(
                    egui::Pos2::new(rrect.left() + 8.0, rrect.top()),
                    egui::Pos2::new(rrect.right() - 8.0, rrect.bottom()),
                );
                let mut rui = ui.new_child(UiBuilder::new().max_rect(ir));
                rui.horizontal_centered(|ui| {
                    let (irect, _) = ui.allocate_exact_size(Vec2::splat(13.0), egui::Sense::hover());
                    icons::paint(
                        ui.painter(),
                        irect,
                        if e.is_dir { Icon::Folder } else { Icon::Code },
                        if e.is_dir { theme::ACCENT } else { theme::MUTED },
                    );
                    ui.label(
                        RichText::new(&e.name)
                            .size(12.0)
                            .color(if is_sel { Color32::WHITE } else { theme::TEXT }),
                    );
                });
                if !e.is_dir {
                    let fs_cm = full_s.clone();
                    let dev_mode = app.p4_dev_mode;
                    resp.context_menu(|ui| {
                        if dev_mode {
                            if ui.button("Checkout (p4 edit)").clicked() {
                                let p = fs_cm.clone();
                                app.run_p4_write(format!("p4 edit {p}"), move |cfg, dev| {
                                    crate::vcs_p4::p4_edit(&cfg, dev, &p)
                                });
                                ui.close_menu();
                            }
                            if ui.button("Mark for Add (p4 add)").clicked() {
                                let p = fs_cm.clone();
                                app.run_p4_write(format!("p4 add {p}"), move |cfg, dev| {
                                    crate::vcs_p4::p4_add(&cfg, dev, &p)
                                });
                                ui.close_menu();
                            }
                            if ui.button("Mark for Delete (p4 delete)").clicked() {
                                let p = fs_cm.clone();
                                app.run_p4_write(format!("p4 delete {p}"), move |cfg, dev| {
                                    crate::vcs_p4::p4_delete(&cfg, dev, &p)
                                });
                                ui.close_menu();
                            }
                            if ui.button("Revert...").clicked() {
                                app.p4_confirm = Some(P4ConfirmAction::Revert {
                                    path: fs_cm.clone(),
                                    unchanged_only: false,
                                });
                                ui.close_menu();
                            }
                            ui.separator();
                        }
                        crate::editors::show_file_context_menu(ui, None, Some(Path::new(&fs_cm)), &fs_cm, None);
                    });
                }
                if resp.clicked() {
                    if e.is_dir {
                        next_dir = Some(full_s);
                    } else {
                        clicked_file = Some(full_s);
                    }
                }
            }
        });

    if let Some(d) = next_dir {
        app.p4_browse_dir = d;
    }
    if let Some(f) = clicked_file {
        app.load_p4_diff(f);
    }
}

pub(super) fn render_p4_history(app: &mut VersioningApp, bui: &mut egui::Ui) {
    bui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let depot_act = !app.history_mode_local;
        if ui
            .add(
                egui::Button::new(RichText::new("Depot CLs").size(10.5).color(if depot_act { theme::ACCENT_TEXT } else { theme::MUTED }))
                    .fill(if depot_act { theme::ACCENT } else { theme::PANEL })
                    .corner_radius(egui::CornerRadius::same(5)),
            )
            .clicked()
        {
            app.history_mode_local = false;
        }
        let local_act = app.history_mode_local;
        if ui
            .add(
                egui::Button::new(RichText::new("Local Edit Log").size(10.5).color(if local_act { theme::ACCENT_TEXT } else { theme::MUTED }))
                    .fill(if local_act { theme::ACCENT } else { theme::PANEL })
                    .corner_radius(egui::CornerRadius::same(5)),
            )
            .clicked()
        {
            app.history_mode_local = true;
            app.refresh_local_logs();
        }
    });
    bui.separator();

    if app.history_mode_local {
        local_history::render_local_edit_log(app, bui);
        return;
    }

    let Some(ref snap) = app.p4_snapshot else {
        bui.centered_and_justified(|ui| {
            ui.label(RichText::new("Connect to load P4 history").color(theme::MUTED));
        });
        return;
    };
    let mut clicked_cl: Option<String> = None;
    let mut clicked_file: Option<(String, usize)> = None;

    ScrollArea::vertical()
        .id_salt("p4_gh_history")
        .auto_shrink([false, false])
        .show(bui, |ui| {
            for cl in &snap.changes {
                let is_sel = app.selected_p4_cl.as_deref() == Some(cl.number.as_str());
                let resp = ui.selectable_label(
                    is_sel,
                    RichText::new(format!("#{}  {} — {}", cl.number, cl.user_client, cl.description))
                        .monospace()
                        .size(11.0),
                );
                if resp.clicked() {
                    clicked_cl = Some(cl.number.clone());
                }
                if is_sel && !app.p4_cl_files.is_empty() {
                    for f in &app.p4_cl_files {
                        if ui
                            .small_button(RichText::new(format!("  {} #{}", f.depot_path, f.rev)).monospace().size(10.5))
                            .clicked()
                        {
                            clicked_file = Some((f.depot_path.clone(), f.rev));
                        }
                    }
                }
            }
        });

    if let Some(num) = clicked_cl {
        app.load_p4_cl(num);
    }
    if let Some((path, rev)) = clicked_file {
        app.load_p4_cl_file_diff(path, rev);
    }
}

pub(super) fn render_p4_depot_browser(app: &mut VersioningApp, bui: &mut egui::Ui) {
    depot_tree::render_p4_depot_tree(app, bui);
}

#[allow(dead_code)]
fn render_p4_depot_browser_legacy(app: &mut VersioningApp, bui: &mut egui::Ui) {
    if app.p4_depot_entries.is_empty() && !app.p4_depot_busy && app.p4_depot_error.is_none() {
        let d = app.p4_depot_dir.clone();
        app.load_p4_depot(d);
    }
    let cur = app.p4_depot_dir.clone();
    let mut nav_to: Option<String> = None;
    let mut pick_file: Option<String> = None;
    let mut dev_edit: Option<String> = None;
    let mut dev_delete: Option<String> = None;
    let mut preview_sync_scope: Option<String> = None;
    let mut preview_reconcile_scope: Option<String> = None;
    let mut switch_stream_target: Option<String> = None;

    let wks_stream = app
        .p4_snapshot
        .as_ref()
        .and_then(|s| s.info.get("Client stream"))
        .cloned()
        .unwrap_or_else(|| "//".into());

    bui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(4.0, 3.0);
        if ui
            .small_button("All Depots (//)")
            .on_hover_text("List all depots on the Perforce server to browse or switch")
            .clicked()
        {
            nav_to = Some("//".into());
        }
        if ui
            .small_button("WKS Stream")
            .on_hover_text("Jump to active workspace stream")
            .clicked()
        {
            nav_to = Some(wks_stream.clone());
        }
        if ui
            .small_button("Get Latest")
            .on_hover_text("Preview and run `p4 sync` for the current depot/folder")
            .clicked()
        {
            let scope = if cur.trim().is_empty() || cur.trim() == "//" {
                format!("{}/...", wks_stream.trim_end_matches('/'))
            } else {
                format!("{}/...", cur.trim_end_matches('/'))
            };
            preview_sync_scope = Some(scope);
        }
        if icons::button(ui, Icon::Up, Vec2::splat(22.0), false, false, "Up one level").clicked() {
            let trimmed = cur.trim_end_matches('/');
            if let Some(idx) = trimmed.rfind('/') {
                if idx <= 2 {
                    nav_to = Some("//".into());
                } else {
                    nav_to = Some(trimmed[..idx].to_string());
                }
            }
        }
        if icons::button(ui, Icon::Refresh, Vec2::splat(22.0), false, false, "Refresh").clicked() {
            nav_to = Some(cur.clone());
        }
    });
    // Clickable breadcrumb bar
    bui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        if ui.small_button("//").clicked() {
            nav_to = Some("//".into());
        }
        let rest = cur.trim().trim_start_matches('/').trim_end_matches('/');
        if !rest.is_empty() {
            let mut acc = String::from("/");
            for seg in rest.split('/').filter(|s| !s.is_empty()) {
                acc.push('/');
                acc.push_str(seg);
                let target = acc.clone();
                ui.label(RichText::new("/").size(10.0).color(theme::MUTED));
                if ui.small_button(seg).clicked() {
                    nav_to = Some(target);
                }
            }
        }
    });
    bui.separator();

    if app.p4_depot_busy {
        bui.centered_and_justified(|ui| {
            ui.add(egui::Spinner::new().color(theme::ACCENT));
        });
        return;
    }
    if let Some(ref err) = app.p4_depot_error {
        bui.label(RichText::new(err).color(theme::ERROR).size(11.0));
        return;
    }

    let q = app.p4_files_search.trim().to_ascii_lowercase();
    let filtered: Vec<_> = app
        .p4_depot_entries
        .iter()
        .filter(|e| q.is_empty() || e.name.to_ascii_lowercase().contains(&q))
        .collect();

    bui.spacing_mut().item_spacing.y = 0.0;
    ScrollArea::vertical()
        .id_salt("p4_depot_list")
        .auto_shrink([false, false])
        .show_rows(bui, 26.0, filtered.len(), |ui, range| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for idx in range {
                let e = filtered[idx];
                let is_sel = !e.is_dir && app.selected_p4_file.as_deref() == Some(e.depot_path.as_str());
                let (rrect, resp) = ui.allocate_exact_size(
                    Vec2::new(ui.available_width(), 26.0),
                    egui::Sense::click(),
                );
                if resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                let bg = if is_sel {
                    theme::NAV_ACTIVE_BG
                } else if resp.hovered() {
                    theme::BTN
                } else {
                    Color32::TRANSPARENT
                };
                if bg != Color32::TRANSPARENT {
                    ui.painter().rect_filled(rrect, egui::CornerRadius::ZERO, bg);
                }
                let ir = egui::Rect::from_min_max(
                    egui::Pos2::new(rrect.left() + 8.0, rrect.top()),
                    egui::Pos2::new(rrect.right() - 8.0, rrect.bottom()),
                );
                let mut rui = ui.new_child(UiBuilder::new().max_rect(ir));
                rui.horizontal_centered(|ui| {
                    let (irect, _) = ui.allocate_exact_size(Vec2::splat(13.0), egui::Sense::hover());
                    icons::paint(
                        ui.painter(),
                        irect,
                        if e.is_dir { Icon::Folder } else { Icon::Code },
                        if e.is_dir { theme::ACCENT } else { theme::MUTED },
                    );
                    ui.add(
                        egui::Label::new(
                            RichText::new(&e.name)
                                .size(11.5)
                                .color(if is_sel { theme::ACCENT } else { theme::TEXT }),
                        )
                        .truncate(),
                    );
                    if !e.is_dir && !e.rev.is_empty() {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(
                                RichText::new(format!("#{}", e.rev))
                                    .monospace()
                                    .size(10.0)
                                    .color(theme::MUTED),
                            );
                        });
                    }
                });

                let dp = e.depot_path.clone();
                let is_dir = e.is_dir;
                let dev_mode = app.p4_dev_mode;
                let is_stream_candidate = is_dir
                    && dp
                        .strip_prefix("//")
                        .map(|r| r.split('/').filter(|s| !s.is_empty()).count() == 2)
                        .unwrap_or(false);
                resp.context_menu(|ui| {
                    if is_dir {
                        if ui.button("Open Folder / Depot").clicked() {
                            nav_to = Some(dp.clone());
                            ui.close_menu();
                        }
                        if ui.button("Get Latest (Preview & Sync)").clicked() {
                            preview_sync_scope = Some(format!("{}/...", dp.trim_end_matches('/')));
                            ui.close_menu();
                        }
                        if ui.button("Reconcile Offline Work (Preview)").clicked() {
                            preview_reconcile_scope = Some(format!("{}/...", dp.trim_end_matches('/')));
                            ui.close_menu();
                        }
                        if dev_mode && is_stream_candidate {
                            ui.separator();
                            if ui.button("Switch Workspace to This Stream...").clicked() {
                                switch_stream_target = Some(dp.clone());
                                ui.close_menu();
                            }
                        }
                    } else {
                        if ui.button("Get Latest (Preview & Sync)").clicked() {
                            preview_sync_scope = Some(dp.clone());
                            ui.close_menu();
                        }
                        if dev_mode && ui.button("Checkout (p4 edit)").clicked() {
                            dev_edit = Some(dp.clone());
                            ui.close_menu();
                        }
                        if dev_mode && ui.button("Mark for Delete (p4 delete)").clicked() {
                            dev_delete = Some(dp.clone());
                            ui.close_menu();
                        }
                    }
                    ui.separator();
                    if ui.button("Copy depot path").clicked() {
                        ui.ctx().copy_text(dp.clone());
                        ui.close_menu();
                    }
                });
                if resp.clicked() {
                    if is_dir {
                        nav_to = Some(dp);
                    } else {
                        pick_file = Some(dp);
                    }
                }
            }
        });

    if let Some(d) = nav_to {
        app.load_p4_depot(d);
    }
    if let Some(f) = pick_file {
        app.load_p4_diff(f);
    }
    if let Some(s) = preview_sync_scope {
        app.preview_p4_sync(s);
    }
    if let Some(s) = preview_reconcile_scope {
        app.preview_p4_reconcile(s);
    }
    if let Some(stream) = switch_stream_target {
        app.p4_queue_confirm_checked = false;
        app.p4_confirm = Some(P4ConfirmAction::SwitchStream { stream });
    }
    if let Some(f) = dev_edit {
        app.run_p4_write(format!("p4 edit {f}"), move |cfg, dev| {
            crate::vcs_p4::p4_edit(&cfg, dev, &f)
        });
    }
    if let Some(f) = dev_delete {
        app.run_p4_write(format!("p4 delete {f}"), move |cfg, dev| {
            crate::vcs_p4::p4_delete(&cfg, dev, &f)
        });
    }
}

pub(super) fn render_p4_team(app: &mut VersioningApp, bui: &mut egui::Ui) {
    let mut refresh = false;
    let mut pick_file: Option<String> = None;

    bui.horizontal(|ui| {
        if icons::button(ui, Icon::Refresh, Vec2::splat(20.0), false, false, "Refresh Team").clicked() {
            refresh = true;
        }
        let l_act = app.p4_team_locked_only;
        if ui
            .add(
                egui::Button::new(RichText::new("Locked").size(10.0).color(if l_act { theme::ERROR } else { theme::MUTED }))
                    .fill(if l_act { theme::ERROR_BG } else { theme::SIDEBAR })
                    .stroke(egui::Stroke::new(1.0_f32, if l_act { theme::ERROR } else { theme::BORDER }))
                    .corner_radius(egui::CornerRadius::same(4)),
            )
            .on_hover_text("Show only files currently locked by teammates")
            .clicked()
        {
            app.p4_team_locked_only = !app.p4_team_locked_only;
        }
        ui.label(
            RichText::new(format!(
                "{} • {} ws",
                app.p4_team_opened.len(),
                app.p4_team_clients.len()
            ))
            .monospace()
            .size(10.5)
            .color(theme::MUTED),
        );
    });
    bui.separator();

    if refresh {
        app.load_p4_team();
    }
    if app.p4_team_busy {
        bui.centered_and_justified(|ui| {
            ui.add(egui::Spinner::new().color(theme::ACCENT));
        });
        return;
    }
    if let Some(ref err) = app.p4_team_error {
        bui.label(RichText::new(err).color(theme::ERROR).size(11.0));
    }

    let q = app.p4_files_search.trim().to_ascii_lowercase();
    ScrollArea::vertical()
        .id_salt("p4_team_scroll")
        .auto_shrink([false, false])
        .show(bui, |ui| {
            ui.label(RichText::new("Active Files (p4 opened -a)").strong().size(11.0).color(theme::ACCENT));
            ui.add_space(3.0);
            for item in &app.p4_team_opened {
                if app.p4_team_locked_only && !item.locked {
                    continue;
                }
                if !q.is_empty()
                    && !item.depot_path.to_ascii_lowercase().contains(&q)
                    && !item.user_client.to_ascii_lowercase().contains(&q)
                {
                    continue;
                }
                ui.horizontal(|ui| {
                    if item.locked {
                        theme::badge(ui, "LOCK", theme::ERROR, theme::ERROR_BG);
                    }
                    ui.label(RichText::new(&item.user_client).monospace().size(10.5).color(theme::WARN));
                    ui.label(RichText::new(&item.action).monospace().size(10.0).color(theme::MUTED));
                });
                let short = item.depot_path.rsplit('/').next().unwrap_or(&item.depot_path);
                if ui
                    .add(egui::Button::new(RichText::new(short).monospace().size(11.0).color(theme::TEXT)).frame(false))
                    .on_hover_text(&item.depot_path)
                    .clicked()
                {
                    pick_file = Some(item.depot_path.clone());
                }
                ui.separator();
            }

            if !app.p4_team_clients.is_empty() {
                ui.add_space(8.0);
                ui.label(RichText::new("Workspaces on This Stream").strong().size(11.0).color(theme::ADDED));
                ui.add_space(3.0);
                for c in &app.p4_team_clients {
                    if !q.is_empty() && !c.client.to_ascii_lowercase().contains(&q) {
                        continue;
                    }
                    ui.label(
                        RichText::new(format!("{}  ({})", c.client, c.updated))
                            .monospace()
                            .size(10.5)
                            .color(theme::TEXT),
                    );
                }
            }
        });

    if let Some(f) = pick_file {
        app.load_p4_diff(f);
    }
}

pub(super) fn render_p4_info(app: &mut VersioningApp, bui: &mut egui::Ui) {
    let mut do_refresh_health = false;
    let mut do_set_ignore: Option<String> = None;
    let mut do_add_rules: Option<(String, Vec<String>)> = None;
    let mut open_folder_path: Option<std::path::PathBuf> = None;

    let text = app
        .p4_snapshot
        .as_ref()
        .map(|s| {
            s.info
                .iter()
                .map(|(k, v)| format!("{k}: {v}"))
                .collect::<Vec<_>>()
                .join("\n")
        })
        .unwrap_or_else(|| "Not connected.".into());

    ScrollArea::both().id_salt("p4_gh_info").show(bui, |ui| {
        // Workspace Health & Build Storage Card
        egui::Frame::new()
            .fill(theme::PANEL)
            .stroke(egui::Stroke::new(1.0_f32, theme::BORDER))
            .corner_radius(egui::CornerRadius::same(8))
            .inner_margin(egui::Margin::symmetric(12, 10))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width().min(560.0));
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Workspace Health & Build Storage")
                            .strong()
                            .size(12.0)
                            .color(theme::TEXT),
                    );
                    if app.p4_health_busy {
                        ui.add(egui::Spinner::new().size(13.0).color(theme::ACCENT));
                    } else if icons::button(ui, Icon::Refresh, Vec2::splat(20.0), false, false, "Rescan workspace storage & P4IGNORE").clicked() {
                        do_refresh_health = true;
                    }
                });
                ui.add_space(6.0);
                // P4IGNORE row
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
                    let ig = &app.p4_ignore_status;
                    if !ig.configured_value.is_empty() {
                        theme::badge(
                            ui,
                            &format!("P4IGNORE: {}", ig.configured_value),
                            theme::ADDED,
                            theme::ADDED_BG,
                        );
                    } else if let Some(ref f) = ig.detected_file {
                        theme::badge(
                            ui,
                            &format!("P4IGNORE not set (found {f})"),
                            theme::WARN,
                            Color32::from_rgba_unmultiplied(251, 191, 36, 36),
                        );
                        if app.p4_dev_mode && ui.small_button("Set P4IGNORE").clicked() {
                            do_set_ignore = Some(f.clone());
                        }
                    } else {
                        theme::badge(ui, "No .p4ignore found", theme::ERROR, theme::ERROR_BG);
                    }
                    if !ig.missing_recommended_rules.is_empty() {
                        if let Some(ref f) = ig.detected_file {
                            let lbl = format!("+ Ignore {}", ig.missing_recommended_rules.join(", "));
                            if app.p4_dev_mode && ui.small_button(lbl).clicked() {
                                do_add_rules = Some((f.clone(), ig.missing_recommended_rules.clone()));
                            }
                        }
                    }
                });
                if !app.p4_storage_stats.is_empty() {
                    ui.add_space(8.0);
                    let total_bytes: u64 = app.p4_storage_stats.iter().map(|s| s.size_bytes).sum();
                    ui.label(
                        RichText::new(format!(
                            "Build/temp folders: {} total",
                            crate::vcs_p4::format_size_bytes(total_bytes)
                        ))
                        .monospace()
                        .size(11.0)
                        .color(theme::WARN),
                    );
                    ui.add_space(4.0);
                    for st in &app.p4_storage_stats {
                        ui.horizontal(|ui| {
                            if icons::button(
                                ui,
                                Icon::FolderOpen,
                                Vec2::splat(18.0),
                                false,
                                false,
                                "Open folder in Explorer",
                            )
                            .clicked()
                            {
                                open_folder_path = Some(st.path.clone());
                            }
                            ui.label(RichText::new(&st.name).monospace().size(11.0).color(theme::TEXT));
                            ui.label(
                                RichText::new(format!(
                                    "{} ({} files)",
                                    crate::vcs_p4::format_size_bytes(st.size_bytes),
                                    st.file_count
                                ))
                                .monospace()
                                .size(10.5)
                                .color(if st.size_bytes > 1024 * 1024 * 1024 {
                                    theme::ERROR
                                } else {
                                    theme::MUTED
                                }),
                            );
                        });
                    }
                }
            });

        ui.add_space(10.0);
        ui.separator();
        ui.add_space(6.0);
        ui.add(
            egui::Label::new(RichText::new(text).monospace().size(11.5).color(theme::TEXT))
                .selectable(true),
        );
        if !app.p4_action_log.is_empty() {
            ui.add_space(10.0);
            ui.separator();
            ui.label(RichText::new("DEV Action Log").strong().size(11.0).color(theme::WARN));
            for line in &app.p4_action_log {
                ui.label(RichText::new(line).monospace().size(10.5).color(theme::MUTED));
            }
        }
    });

    if do_refresh_health {
        app.refresh_p4_health();
    }
    if let Some(fname) = do_set_ignore {
        app.run_p4_write(format!("p4 set P4IGNORE={fname}"), move |cfg, dev| {
            crate::vcs_p4::set_p4ignore_value(&cfg, dev, &fname)
        });
        app.refresh_p4_health();
    }
    if let Some((fname, rules)) = do_add_rules {
        let ws = std::path::PathBuf::from(app.p4_config.workspace_dir.trim());
        app.run_p4_write(format!("update {fname}"), move |_cfg, dev| {
            crate::vcs_p4::append_p4ignore_rules(&ws, &fname, dev, &rules)
        });
        app.refresh_p4_health();
    }
    if let Some(p) = open_folder_path {
        let _ = std::process::Command::new("explorer").arg(p).spawn();
    }
}

