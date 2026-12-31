use super::*;

const DAY_PRESETS: &[&str] = &["All Days", "Today", "Yesterday", "Last 7 Days", "Last 30 Days"];
const TIME_PRESETS: &[&str] = &[
    "All Day",
    "Last 1h",
    "Last 6h",
    "Morning (06-12)",
    "Afternoon (12-18)",
    "Evening (18-24)",
    "Night (00-06)",
];
const ACTION_PRESETS: &[&str] = &[
    "All",
    "inline_save",
    "p4_edit",
    "p4_delete",
    "p4_revert",
    "p4_sync",
    "p4_submit",
    "p4_shelve",
    "p4_action",
];

pub(super) fn render_local_edit_log(app: &mut VersioningApp, bui: &mut egui::Ui) {
    if app.local_logs.is_empty() && !app.local_logs_busy {
        app.refresh_local_logs();
    }

    let mut need_refresh = false;
    let mut pick_row: Option<crate::activity_db::EditLogRow> = None;
    let mut do_clear = false;
    let mut do_export = false;

    // Filter row 1: search + refresh + sort ASC/DESC + scope + export + clear
    bui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(4.0, 3.0);
        let sw = (ui.available_width() - 120.0).clamp(80.0, 220.0);
        let search_resp = ui.add_sized(
            Vec2::new(sw, 22.0),
            egui::TextEdit::singleline(&mut app.local_log_search)
                .hint_text("Filter file or summary..."),
        );
        if search_resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            need_refresh = true;
        }
        if icons::button(ui, Icon::Refresh, Vec2::splat(22.0), false, false, "Refresh local edit log").clicked() {
            need_refresh = true;
        }
        let sort_lbl = if app.local_log_asc { "ASC ↑" } else { "DESC ↓" };
        if ui
            .small_button(sort_lbl)
            .on_hover_text("Toggle chronological sort order (Newest first / Oldest first)")
            .clicked()
        {
            app.local_log_asc = !app.local_log_asc;
            need_refresh = true;
        }
        let scope_lbl = if app.local_log_all_projects { "All Proj" } else { "This Proj" };
        if ui
            .small_button(scope_lbl)
            .on_hover_text("Toggle between current workspace only and all projects")
            .clicked()
        {
            app.local_log_all_projects = !app.local_log_all_projects;
            need_refresh = true;
        }
        if ui.small_button("CSV").on_hover_text("Export filtered edit log to CSV").clicked() {
            do_export = true;
        }
        if ui.small_button("Clear").on_hover_text("Clear stored SQLite edit log for current scope").clicked() {
            do_clear = true;
        }
    });

    // Filter row 2: Day dropdown, Time dropdown, Action dropdown
    bui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(5.0, 3.0);
        egui::ComboBox::from_id_salt("local_log_day_cb")
            .selected_text(&app.local_log_day_filter)
            .width(104.0)
            .show_ui(ui, |ui| {
                for preset in DAY_PRESETS {
                    if ui
                        .selectable_value(&mut app.local_log_day_filter, (*preset).to_string(), *preset)
                        .clicked()
                    {
                        need_refresh = true;
                    }
                }
                if !app.local_log_days.is_empty() {
                    ui.separator();
                    let days = app.local_log_days.clone();
                    for d in days {
                        if ui
                            .selectable_value(&mut app.local_log_day_filter, d.clone(), d)
                            .clicked()
                        {
                            need_refresh = true;
                        }
                    }
                }
            });

        egui::ComboBox::from_id_salt("local_log_time_cb")
            .selected_text(&app.local_log_time_filter)
            .width(114.0)
            .show_ui(ui, |ui| {
                for preset in TIME_PRESETS {
                    if ui
                        .selectable_value(&mut app.local_log_time_filter, (*preset).to_string(), *preset)
                        .clicked()
                    {
                        need_refresh = true;
                    }
                }
            });

        egui::ComboBox::from_id_salt("local_log_action_cb")
            .selected_text(&app.local_log_action_filter)
            .width(96.0)
            .show_ui(ui, |ui| {
                for preset in ACTION_PRESETS {
                    if ui
                        .selectable_value(&mut app.local_log_action_filter, (*preset).to_string(), *preset)
                        .clicked()
                    {
                        need_refresh = true;
                    }
                }
            });
    });

    if need_refresh {
        app.refresh_local_logs();
    }
    if do_clear {
        let proj = if app.local_log_all_projects {
            None
        } else {
            let ws = app.p4_config.workspace_dir.trim();
            if ws.is_empty() { None } else { Some(ws) }
        };
        let _ = crate::activity_db::clear_logs(proj);
        app.selected_local_log_id = None;
        app.refresh_local_logs();
    }
    if do_export {
        if let Some(path) = rfd::FileDialog::new()
            .set_file_name("depotlens_edit_log.csv")
            .add_filter("CSV", &["csv"])
            .save_file()
        {
            let mut csv = String::from("date,time,action,source,project,path,size_bytes,summary\n");
            for r in &app.local_logs {
                let sum = r.summary.replace('"', "\"\"");
                csv.push_str(&format!(
                    "{},{},{},{},\"{}\",\"{}\",{},\"{}\"\n",
                    r.date_str, r.time_str, r.action, r.source, r.project_root, r.rel_path, r.size_bytes, sum
                ));
            }
            let _ = std::fs::write(path, csv);
        }
    }

    bui.separator();

    if app.local_logs_busy {
        bui.horizontal(|ui| {
            ui.add(egui::Spinner::new().size(12.0).color(theme::ACCENT));
            ui.label(RichText::new("Querying SQLite activity log...").size(10.5).color(theme::MUTED));
        });
    }

    let row_count = app.local_logs.len();
    bui.spacing_mut().item_spacing.y = 0.0;
    ScrollArea::vertical()
        .id_salt("p4_local_edit_log_scroll")
        .auto_shrink([false, false])
        .show_rows(bui, 38.0, row_count.max(1), |ui, range| {
            if row_count == 0 {
                ui.label(
                    RichText::new("No local edits logged yet. Inline saves and P4 actions are recorded automatically to SQLite.")
                        .size(10.5)
                        .color(theme::MUTED),
                );
                return;
            }
            for i in range {
                let r = &app.local_logs[i];
                let is_sel = app.selected_local_log_id == Some(r.id);
                let (rrect, resp) = ui.allocate_exact_size(
                    Vec2::new(ui.available_width(), 38.0),
                    egui::Sense::click(),
                );
                workspace_shell::paint_floating_table_row(ui, rrect, is_sel, resp.hovered());
                let mut rui = ui.new_child(UiBuilder::new().max_rect(rrect.shrink2(Vec2::new(8.0, 3.0))));
                rui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    ui.horizontal(|ui| {
                        let acol = match r.action.as_str() {
                            "inline_save" => theme::ADDED,
                            "p4_delete" | "p4_revert" => theme::ERROR,
                            "p4_submit" | "p4_shelve" => theme::ACCENT,
                            _ => theme::WARN,
                        };
                        ui.label(RichText::new(&r.action).monospace().strong().size(9.5).color(acol));
                        let fname = r.rel_path.rsplit('/').next().unwrap_or(&r.rel_path);
                        ui.add(egui::Label::new(RichText::new(fname).strong().size(11.0).color(theme::TEXT)).truncate());
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(
                                RichText::new(format!("{} {}", r.date_str, r.time_str))
                                    .monospace()
                                    .size(9.0)
                                    .color(theme::MUTED),
                            );
                        });
                    });
                    ui.horizontal(|ui| {
                        let sub = if r.summary.is_empty() {
                            r.rel_path.clone()
                        } else {
                            format!("{} • {}", r.rel_path, r.summary)
                        };
                        ui.add(egui::Label::new(RichText::new(sub).monospace().size(9.5).color(theme::MUTED)).truncate());
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if r.size_bytes > 0 {
                                ui.label(
                                    RichText::new(crate::vcs_p4::format_size_bytes(r.size_bytes))
                                        .monospace()
                                        .size(9.0)
                                        .color(theme::MUTED),
                                );
                            }
                            if r.has_diff {
                                theme::badge(ui, "DIFF", theme::ADDED, theme::ADDED_BG);
                            }
                        });
                    });
                });
                if resp.clicked() {
                    pick_row = Some(r.clone());
                }
            }
        });

    if let Some(row) = pick_row {
        app.load_local_log_diff(row);
    }
}
