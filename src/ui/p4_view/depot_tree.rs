use super::*;

struct DepotTreeRow {
    depth: usize,
    entry: crate::vcs_p4::P4DepotEntry,
    is_expanded: bool,
    is_loading: bool,
}

fn flatten_depot_tree(
    cache: &std::collections::HashMap<String, Vec<crate::vcs_p4::P4DepotEntry>>,
    expanded: &std::collections::HashSet<String>,
    loading: &std::collections::HashSet<String>,
    parent_key: &str,
    depth: usize,
    q: &str,
    out: &mut Vec<DepotTreeRow>,
) {
    let Some(children) = cache.get(parent_key) else {
        return;
    };
    for e in children {
        let is_exp = e.is_dir && expanded.contains(&e.depot_path);
        let is_load = e.is_dir && loading.contains(&e.depot_path);
        let matches = q.is_empty() || e.name.to_ascii_lowercase().contains(q) || e.depot_path.to_ascii_lowercase().contains(q);
        if e.is_dir || matches {
            out.push(DepotTreeRow {
                depth,
                entry: e.clone(),
                is_expanded: is_exp,
                is_loading: is_load,
            });
            if is_exp {
                flatten_depot_tree(cache, expanded, loading, &e.depot_path, depth + 1, q, out);
            }
        }
    }
}

pub(super) fn render_p4_depot_tree(app: &mut VersioningApp, bui: &mut egui::Ui) {
    if !app.p4_depot_tree_cache.contains_key("//")
        && !app.p4_depot_loading_nodes.contains("//")
        && app.p4_depot_error.is_none()
    {
        app.init_p4_depot_tree();
    }

    let wks_client = app
        .p4_snapshot
        .as_ref()
        .and_then(|s| s.info.get("Client name").cloned())
        .unwrap_or_else(|| app.p4_config.client.clone());
    let wks_stream = app
        .p4_snapshot
        .as_ref()
        .and_then(|s| s.info.get("Client stream").cloned())
        .unwrap_or_else(|| "//".into());
    let wks_label = if wks_stream == "//" {
        wks_client.clone()
    } else {
        let st_short = wks_stream.rsplit('/').next().unwrap_or(&wks_stream);
        format!("{wks_client} ({st_short})")
    };

    let mut toggle_expand: Option<String> = None;
    let mut select_node: Option<(String, bool)> = None;
    let mut preview_sync_scope: Option<String> = None;
    let mut preview_reconcile_scope: Option<String> = None;
    let mut switch_stream_target: Option<String> = None;
    let mut dev_edit: Option<String> = None;
    let mut dev_delete: Option<String> = None;

    // P4V-style active workspace + stream header bar
    egui::Frame::new()
        .fill(theme::SIDEBAR)
        .stroke(egui::Stroke::new(1.0_f32, theme::BORDER))
        .inner_margin(egui::Margin::symmetric(8, 5))
        .show(bui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.add(
                    egui::Label::new(RichText::new(&wks_label).monospace().strong().size(10.5).color(theme::TEXT))
                        .truncate(),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if icons::button(ui, Icon::Refresh, Vec2::splat(20.0), false, false, "Refresh Depot Tree").clicked() {
                        app.p4_depot_tree_cache.clear();
                        app.init_p4_depot_tree();
                    }
                    if ui
                        .small_button("Get Latest")
                        .on_hover_text("Preview and run `p4 sync` for selected depot/stream")
                        .clicked()
                    {
                        let base = app
                            .p4_depot_selected_node
                            .as_ref()
                            .map(|(p, _)| p.clone())
                            .unwrap_or_else(|| wks_stream.clone());
                        let scope = if base == "//" || base.is_empty() {
                            format!("{}/...", wks_stream.trim_end_matches('/'))
                        } else {
                            format!("{}/...", base.trim_end_matches('/'))
                        };
                        preview_sync_scope = Some(scope);
                    }
                });
            });
        });

    if let Some(ref err) = app.p4_depot_error {
        bui.label(RichText::new(err).color(theme::ERROR).size(10.5));
    }

    let q = app.p4_files_search.trim().to_ascii_lowercase();
    let mut rows = Vec::new();
    flatten_depot_tree(
        &app.p4_depot_tree_cache,
        &app.p4_depot_expanded,
        &app.p4_depot_loading_nodes,
        "//",
        0,
        &q,
        &mut rows,
    );

    bui.spacing_mut().item_spacing.y = 0.0;
    ScrollArea::vertical()
        .id_salt("p4_depot_tree_scroll")
        .auto_shrink([false, false])
        .show_rows(bui, 24.0, rows.len().max(1), |ui, range| {
            if rows.is_empty() {
                if !app.p4_depot_loading_nodes.is_empty() {
                    ui.horizontal(|ui| {
                        ui.add(egui::Spinner::new().size(12.0).color(theme::ACCENT));
                        ui.label(RichText::new("Loading depots...").size(10.5).color(theme::MUTED));
                    });
                } else {
                    ui.label(RichText::new("No depots found. Check P4 connection or click Refresh.").size(10.5).color(theme::MUTED));
                }
                return;
            }
            for i in range {
                let row = &rows[i];
                let e = &row.entry;
                let is_sel = app
                    .p4_depot_selected_node
                    .as_ref()
                    .map(|(p, _)| p == &e.depot_path)
                    .unwrap_or(false);
                let (rrect, resp) = ui.allocate_exact_size(
                    Vec2::new(ui.available_width(), 24.0),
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
                if is_sel {
                    ui.painter().rect_filled(
                        egui::Rect::from_min_size(rrect.min, Vec2::new(2.0, rrect.height())),
                        egui::CornerRadius::ZERO,
                        theme::ACCENT,
                    );
                }

                let indent = (row.depth as f32) * 14.0;
                let ir = egui::Rect::from_min_max(
                    egui::Pos2::new(rrect.left() + 6.0 + indent, rrect.top()),
                    egui::Pos2::new(rrect.right() - 6.0, rrect.bottom()),
                );
                let mut rui = ui.new_child(UiBuilder::new().max_rect(ir));
                rui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    if e.is_dir {
                        let ch_txt = if row.is_loading {
                            "~"
                        } else if row.is_expanded {
                            "v"
                        } else {
                            ">"
                        };
                        if ui
                            .add(
                                egui::Button::new(RichText::new(ch_txt).monospace().size(10.0).color(theme::MUTED))
                                    .fill(Color32::TRANSPARENT)
                                    .stroke(egui::Stroke::NONE)
                                    .min_size(Vec2::splat(14.0)),
                            )
                            .clicked()
                        {
                            toggle_expand = Some(e.depot_path.clone());
                        }
                        let (irect, _) = ui.allocate_exact_size(Vec2::splat(12.0), egui::Sense::hover());
                        let icon = if row.depth == 0 { Icon::Depot } else { Icon::Folder };
                        let col = if row.depth == 0 { theme::ACCENT } else if row.depth == 1 { theme::ADDED } else { theme::MUTED };
                        icons::paint(ui.painter(), irect, icon, col);
                        let label = if row.depth == 1 {
                            format!("{} ({})", e.name, e.name)
                        } else {
                            e.name.clone()
                        };
                        ui.add(
                            egui::Label::new(
                                RichText::new(label)
                                    .size(11.0)
                                    .color(if is_sel { theme::ACCENT } else { theme::TEXT }),
                            )
                            .truncate(),
                        );
                    } else {
                        ui.add_space(14.0);
                        let dot_col = if !e.have_rev.is_empty() && e.have_rev == e.rev {
                            theme::ADDED
                        } else if !e.have_rev.is_empty() {
                            theme::WARN
                        } else {
                            theme::MUTED
                        };
                        let (drect, _) = ui.allocate_exact_size(Vec2::splat(8.0), egui::Sense::hover());
                        ui.painter().circle_filled(drect.center(), 3.0, dot_col);
                        let meta_txt = if !e.rev.is_empty() {
                            let h = if e.have_rev.is_empty() { "0" } else { e.have_rev.as_str() };
                            let ft = if e.file_type.is_empty() {
                                String::new()
                            } else {
                                format!(" <{}>", e.file_type)
                            };
                            format!("{} #{h}/{}{ft}", e.name, e.rev)
                        } else {
                            e.name.clone()
                        };
                        ui.add(
                            egui::Label::new(
                                RichText::new(meta_txt)
                                    .monospace()
                                    .size(10.5)
                                    .color(if is_sel { theme::ACCENT } else { theme::TEXT }),
                            )
                            .truncate(),
                        );
                    }
                });

                let dp = e.depot_path.clone();
                let is_dir = e.is_dir;
                let dev_mode = app.p4_dev_mode;
                let is_stream = is_dir && row.depth == 1;
                resp.context_menu(|ui| {
                    if is_dir {
                        if ui.button("Expand / Collapse").clicked() {
                            toggle_expand = Some(dp.clone());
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
                        if dev_mode && is_stream {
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
                    select_node = Some((dp.clone(), is_dir));
                    if is_dir && !app.p4_depot_expanded.contains(&dp) {
                        toggle_expand = Some(dp);
                    }
                }
            }
        });

    if let Some(path) = toggle_expand {
        if app.p4_depot_expanded.contains(&path) {
            app.p4_depot_expanded.remove(&path);
        } else {
            app.p4_depot_expanded.insert(path.clone());
            if !app.p4_depot_tree_cache.contains_key(&path) {
                app.load_p4_depot_node(path);
            }
        }
    }
    if let Some((path, is_dir)) = select_node {
        app.load_p4_depot_activity(path.clone(), is_dir);
        if !is_dir {
            app.load_p4_diff(path);
        }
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

pub(super) fn render_p4_depot_inspector(app: &mut VersioningApp, ui: &mut egui::Ui) {
    let Some((sel_path, is_dir)) = app.p4_depot_selected_node.clone() else {
        ui.centered_and_justified(|ui| {
            ui.label(RichText::new("Select a depot, stream, or folder on the left to inspect users and update history.").size(12.0).color(theme::MUTED));
        });
        return;
    };
    let is_stream = is_dir
        && sel_path
            .strip_prefix("//")
            .map(|r| r.split('/').filter(|s| !s.is_empty()).count() == 2)
            .unwrap_or(false);

    let mut do_sync = false;
    let mut do_refresh = false;
    let mut do_switch = false;

    egui::Frame::new()
        .fill(theme::SIDEBAR)
        .stroke(egui::Stroke::new(1.0_f32, theme::BORDER))
        .inner_margin(egui::Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new(&sel_path).monospace().strong().size(13.0).color(theme::TEXT));
                if app.p4_depot_activity_busy {
                    ui.add(egui::Spinner::new().size(12.0).color(theme::ACCENT));
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button("Refresh").clicked() {
                        do_refresh = true;
                    }
                    if ui.small_button("Get Latest").clicked() {
                        do_sync = true;
                    }
                    if is_stream && app.p4_dev_mode && ui.small_button("Switch Stream...").clicked() {
                        do_switch = true;
                    }
                });
            });
        });
    if do_refresh {
        app.load_p4_depot_activity(sel_path.clone(), is_dir);
    }
    if do_sync {
        app.preview_p4_sync(format!("{}/...", sel_path.trim_end_matches('/')));
    }
    if do_switch {
        app.p4_queue_confirm_checked = false;
        app.p4_confirm = Some(P4ConfirmAction::SwitchStream { stream: sel_path.clone() });
    }

    ScrollArea::vertical()
        .id_salt("p4_depot_inspector_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let Some(ref act) = app.p4_depot_activity else {
                let msg = if app.p4_depot_activity_busy {
                    "Loading depot activity..."
                } else {
                    "Click Refresh to load activity."
                };
                ui.label(RichText::new(msg).size(11.0).color(theme::MUTED));
                return;
            };
            ui.add_space(10.0);
            ui.label(RichText::new(format!("LAST UPDATED HISTORY ({})", act.recent_updates.len())).size(10.5).strong().color(theme::MUTED));
            ui.add_space(4.0);
            if act.recent_updates.is_empty() {
                ui.label(RichText::new("No submitted changes found.").size(11.0).color(theme::MUTED));
            } else {
                for ch in &act.recent_updates {
                    egui::Frame::new()
                        .fill(theme::PANEL)
                        .stroke(egui::Stroke::new(1.0_f32, theme::BORDER))
                        .corner_radius(egui::CornerRadius::same(5))
                        .inner_margin(egui::Margin::symmetric(10, 6))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(format!("CL {}", ch.number)).monospace().strong().size(11.0).color(theme::ACCENT));
                                ui.label(RichText::new(&ch.user_client).strong().size(11.0).color(theme::ADDED));
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    ui.label(RichText::new(&ch.date).monospace().size(10.0).color(theme::MUTED));
                                });
                            });
                            if !ch.description.is_empty() {
                                ui.label(RichText::new(&ch.description).size(10.5).color(theme::TEXT));
                            }
                        });
                }
            }

            ui.add_space(12.0);
            ui.label(RichText::new(format!("ACTIVE USERS / CURRENTLY USING ({})", act.active_users.len())).size(10.5).strong().color(theme::MUTED));
            ui.add_space(4.0);
            if act.active_users.is_empty() {
                ui.label(RichText::new("No users currently have files opened here.").size(11.0).color(theme::MUTED));
            } else {
                for u in act.active_users.iter().take(40) {
                    egui::Frame::new()
                        .fill(theme::PANEL)
                        .stroke(egui::Stroke::new(1.0_f32, if u.locked { theme::ERROR } else { theme::BORDER }))
                        .corner_radius(egui::CornerRadius::same(5))
                        .inner_margin(egui::Margin::symmetric(10, 5))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(&u.user_client).monospace().size(10.5).color(theme::TEXT));
                                ui.label(RichText::new(&u.action).monospace().size(10.0).color(theme::WARN));
                                if u.locked {
                                    theme::badge(ui, "LOCKED", theme::ERROR, theme::ERROR_BG);
                                }
                            });
                            ui.add(egui::Label::new(RichText::new(&u.depot_path).monospace().size(10.0).color(theme::MUTED)).truncate());
                        });
                }
            }

            if !act.stream_clients.is_empty() {
                ui.add_space(12.0);
                ui.label(RichText::new(format!("WORKSPACES / USERS ON STREAM ({})", act.stream_clients.len())).size(10.5).strong().color(theme::MUTED));
                ui.add_space(4.0);
                for c in act.stream_clients.iter().take(30) {
                    egui::Frame::new()
                        .fill(theme::PANEL)
                        .stroke(egui::Stroke::new(1.0_f32, theme::BORDER))
                        .corner_radius(egui::CornerRadius::same(5))
                        .inner_margin(egui::Margin::symmetric(10, 5))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(&c.client).monospace().size(10.5).color(theme::TEXT));
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    ui.label(RichText::new(&c.updated).monospace().size(10.0).color(theme::MUTED));
                                });
                            });
                        });
                }
            }
        });
}
