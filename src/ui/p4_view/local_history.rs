use super::*;

const PAGE_SIZE: usize = 25;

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
    "external_edit",
    "p4_edit",
    "p4_delete",
    "p4_revert",
    "p4_sync",
    "p4_submit",
    "p4_shelve",
    "p4_action",
];

fn export_logs_csv(logs: &[crate::activity_db::EditLogRow]) {
    if let Some(path) = rfd::FileDialog::new()
        .set_file_name("depotlens_edit_log.csv")
        .add_filter("CSV", &["csv"])
        .save_file()
    {
        let mut csv = String::from("date,time,user,action,source,project,path,size_bytes,summary\n");
        for r in logs {
            let sum = r.summary.replace('"', "\"\"");
            csv.push_str(&format!(
                "{},{},{},{},{},\"{}\",\"{}\",{},\"{}\"\n",
                r.date_str,
                r.time_str,
                r.user_name,
                r.action,
                r.source,
                r.project_root,
                r.rel_path,
                r.size_bytes,
                sum
            ));
        }
        let _ = std::fs::write(path, csv);
    }
}

pub(super) fn render_local_edit_log(app: &mut VersioningApp, bui: &mut egui::Ui) {
    if app.local_logs.is_empty() && !app.local_logs_busy {
        app.refresh_local_logs();
    }

    let mut need_refresh = false;
    let mut pick_row: Option<crate::activity_db::EditLogRow> = None;
    let mut do_clear = false;
    let mut do_export = false;
    let mut do_scan = false;

    let sources = app.local_log_project_sources();
    let active_root = app.active_local_log_root();
    let active_proj_label = if let Some(ref ar) = active_root {
        sources
            .iter()
            .find(|(r, _, _)| r.eq_ignore_ascii_case(ar))
            .map(|(_, l, k)| format!("{k}: {l}"))
            .unwrap_or_else(|| ar.rsplit('/').next().unwrap_or(ar).to_string())
    } else {
        "All Projects".to_string()
    };
    let user_display = if app.p4_config.user.trim().is_empty() {
        std::env::var("USERNAME").unwrap_or_else(|_| "local".to_string())
    } else {
        app.p4_config.user.trim().to_string()
    };

    let mut picked_proj: Option<String> = None;

    // Unified flush top toolbar card (matches left_pane.rs alignment)
    egui::Frame::new()
        .fill(theme::PANEL)
        .stroke(egui::Stroke::new(1.0_f32, theme::BORDER))
        .inner_margin(egui::Margin::symmetric(8, 6))
        .show(bui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().interact_size.y = 22.0;
            ui.spacing_mut().button_padding = Vec2::new(6.0, 2.0);
            ui.spacing_mut().item_spacing = Vec2::new(4.0, 5.0);

            // Row 1: Header + muted user + Scan Now + overflow menu
            let rw = ui.available_width();
            ui.allocate_ui_with_layout(
                Vec2::new(rw, 22.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.label(
                        RichText::new("LOCAL DEV LOG")
                            .strong()
                            .size(12.0)
                            .color(theme::TEXT),
                    );
                    theme::badge(
                        ui,
                        &format!("{}", app.local_logs.len()),
                        theme::ACCENT,
                        theme::NAV_ACTIVE_BG,
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        ui.menu_button("⋯", |ui| {
                            if ui.button("Export CSV...").clicked() {
                                do_export = true;
                                ui.close_menu();
                            }
                            if ui.button("Clear Log (Current Scope)").clicked() {
                                do_clear = true;
                                ui.close_menu();
                            }
                        });
                        if ui
                            .add_sized(
                                Vec2::new(72.0, 22.0),
                                egui::Button::new(
                                    RichText::new("Scan Now")
                                        .strong()
                                        .size(10.0)
                                        .color(theme::ACCENT_TEXT),
                                )
                                .fill(theme::ACCENT)
                                .corner_radius(egui::CornerRadius::same(4)),
                            )
                            .on_hover_text(
                                "Record current changed workspace files into SQLite Dev Log",
                            )
                            .clicked()
                        {
                            do_scan = true;
                        }
                        ui.add(
                            egui::Label::new(
                                RichText::new(format!("@{user_display}"))
                                    .size(9.5)
                                    .color(theme::MUTED),
                            )
                            .truncate(),
                        );
                    });
                },
            );

            // Row 2: Full-width Project selector
            let rw = ui.available_width();
            ui.allocate_ui_with_layout(
                Vec2::new(rw, 22.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    let full_w = ui.available_width();
                    let cb_resp = egui::ComboBox::from_id_salt("local_log_proj_cb")
                        .selected_text(format!("Project: {active_proj_label}"))
                        .truncate()
                        .width(full_w)
                        .show_ui(ui, |ui| {
                            for (root, label, kind) in &sources {
                                let is_act = active_root
                                    .as_deref()
                                    .map(|r| r.eq_ignore_ascii_case(root))
                                    .unwrap_or(false);
                                if ui
                                    .selectable_label(is_act, format!("{kind}: {label}"))
                                    .on_hover_text(root.as_str())
                                    .clicked()
                                {
                                    picked_proj = Some(root.clone());
                                }
                            }
                            ui.separator();
                            if ui
                                .selectable_label(active_root.is_none(), "All Projects")
                                .clicked()
                            {
                                picked_proj = Some("__ALL__".to_string());
                            }
                        });
                    if let Some(ref ar) = active_root {
                        cb_resp.response.on_hover_text(ar.as_str());
                    }
                },
            );

            // Row 3: Search + compact toggles (exact mirror of left_pane.rs Row 1)
            let rw = ui.available_width();
            ui.allocate_ui_with_layout(
                Vec2::new(rw, 22.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    let (srect, _) =
                        ui.allocate_exact_size(Vec2::splat(13.0), egui::Sense::hover());
                    icons::paint(ui.painter(), srect, Icon::Search, theme::MUTED);
                    let clear_w = if app.local_log_search.is_empty() {
                        0.0
                    } else {
                        26.0
                    };
                    let right_controls_w = clear_w + 26.0 + 30.0 + 26.0;
                    let sw = (ui.available_width() - right_controls_w).max(60.0);
                    let search_resp = ui.add_sized(
                        Vec2::new(sw, 22.0),
                        egui::TextEdit::singleline(&mut app.local_log_search)
                            .hint_text("Search files..."),
                    );
                    if search_resp.changed() {
                        app.local_log_page = 0;
                    }
                    if search_resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        need_refresh = true;
                    }
                    if !app.local_log_search.is_empty()
                        && ui
                            .add_sized(Vec2::new(22.0, 22.0), egui::Button::new("×"))
                            .on_hover_text("Clear search")
                            .clicked()
                    {
                        app.local_log_search.clear();
                        app.local_log_page = 0;
                        need_refresh = true;
                    }
                    if icons::button(
                        ui,
                        Icon::Code,
                        Vec2::splat(22.0),
                        app.local_log_code_only,
                        false,
                        "Code files only (.cpp, .h, .rs, .cs, .ini, etc.)",
                    )
                    .clicked()
                    {
                        app.local_log_code_only = !app.local_log_code_only;
                        app.local_log_page = 0;
                    }
                    let sort_lbl = if app.local_log_asc { "↑" } else { "↓" };
                    let sort_tip = if app.local_log_asc {
                        "Sorted oldest first (click for newest first)"
                    } else {
                        "Sorted newest first (click for oldest first)"
                    };
                    if ui
                        .add_sized(Vec2::new(26.0, 22.0), egui::Button::new(sort_lbl))
                        .on_hover_text(sort_tip)
                        .clicked()
                    {
                        app.local_log_asc = !app.local_log_asc;
                        need_refresh = true;
                    }
                    if icons::button(
                        ui,
                        Icon::Refresh,
                        Vec2::splat(22.0),
                        false,
                        false,
                        "Refresh local edit log",
                    )
                    .clicked()
                    {
                        need_refresh = true;
                    }
                },
            );

            // Row 4: 3 equal-width Date / Time / Type dropdowns (zero overlap at any width)
            let short_day = match app.local_log_day_filter.as_str() {
                "All Days" => "All",
                "Last 7 Days" => "7d",
                "Last 30 Days" => "30d",
                other => other,
            }
            .to_string();
            let short_time = match app.local_log_time_filter.as_str() {
                "All Day" => "All",
                "Morning (06-12)" => "06-12",
                "Afternoon (12-18)" => "12-18",
                "Evening (18-24)" => "18-24",
                "Night (00-06)" => "00-06",
                other => other,
            }
            .to_string();
            let short_action = match app.local_log_action_filter.as_str() {
                "inline_save" => "save",
                "external_edit" => "ext",
                "p4_edit" => "edit",
                "p4_delete" => "del",
                "p4_revert" => "rev",
                "p4_sync" => "sync",
                "p4_submit" => "submit",
                "p4_shelve" => "shelve",
                "p4_action" => "p4",
                other => other,
            }
            .to_string();

            ui.columns(3, |cols| {
                let w0 = cols[0].available_width();
                egui::ComboBox::from_id_salt("local_log_day_cb")
                    .selected_text(format!("Date: {short_day}"))
                    .truncate()
                    .width(w0)
                    .show_ui(&mut cols[0], |ui| {
                        for preset in DAY_PRESETS {
                            if ui
                                .selectable_value(
                                    &mut app.local_log_day_filter,
                                    (*preset).to_string(),
                                    *preset,
                                )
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
                                    .selectable_value(
                                        &mut app.local_log_day_filter,
                                        d.clone(),
                                        d,
                                    )
                                    .clicked()
                                {
                                    need_refresh = true;
                                }
                            }
                        }
                    });

                let w1 = cols[1].available_width();
                egui::ComboBox::from_id_salt("local_log_time_cb")
                    .selected_text(format!("Time: {short_time}"))
                    .truncate()
                    .width(w1)
                    .show_ui(&mut cols[1], |ui| {
                        for preset in TIME_PRESETS {
                            if ui
                                .selectable_value(
                                    &mut app.local_log_time_filter,
                                    (*preset).to_string(),
                                    *preset,
                                )
                                .clicked()
                            {
                                need_refresh = true;
                            }
                        }
                    });

                let w2 = cols[2].available_width();
                egui::ComboBox::from_id_salt("local_log_action_cb")
                    .selected_text(format!("Type: {short_action}"))
                    .truncate()
                    .width(w2)
                    .show_ui(&mut cols[2], |ui| {
                        for preset in ACTION_PRESETS {
                            if ui
                                .selectable_value(
                                    &mut app.local_log_action_filter,
                                    (*preset).to_string(),
                                    *preset,
                                )
                                .clicked()
                            {
                                need_refresh = true;
                            }
                        }
                    });
            });
        });

    if do_scan {
        app.snapshot_current_changes_to_db();
    }
    if do_export {
        export_logs_csv(&app.local_logs);
    }
    if do_clear {
        let active_root = app.active_local_log_root();
        let _ = crate::activity_db::clear_logs(active_root.as_deref());
        app.selected_local_log_id = None;
        need_refresh = true;
    }
    if let Some(p) = picked_proj {
        if p == "__ALL__" {
            app.local_log_all_projects = true;
            app.local_log_project_filter = "__ALL__".to_string();
        } else {
            app.local_log_all_projects = false;
            app.local_log_project_filter = p;
        }
        app.local_log_scope.clear();
        app.local_log_page = 0;
        need_refresh = true;
    }
    if need_refresh {
        app.refresh_local_logs();
    }

    // Flush dynamic scope pills (reuses workspace_shell::render_scope_pills)
    let mut scope_counts: std::collections::BTreeMap<String, usize> =
        std::collections::BTreeMap::new();
    for r in &app.local_logs {
        let seg = r.rel_path.trim_start_matches('/');
        let top = if let Some((first, _)) = seg.split_once('/') {
            first.to_string()
        } else {
            "(root)".to_string()
        };
        *scope_counts.entry(top).or_insert(0) += 1;
    }
    let mut scope_pills: Vec<(String, usize)> = scope_counts.into_iter().collect();
    scope_pills.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    if workspace_shell::render_scope_pills(bui, &mut app.local_log_scope, &scope_pills) {
        app.local_log_page = 0;
    }

    if app.local_logs_busy {
        bui.horizontal(|ui| {
            ui.add(egui::Spinner::new().size(12.0).color(theme::ACCENT));
            ui.label(
                RichText::new("Querying SQLite activity log...")
                    .size(10.5)
                    .color(theme::MUTED),
            );
        });
    }

    let search_q = app.local_log_search.trim().to_ascii_lowercase();
    let filtered_indices: Vec<usize> = app
        .local_logs
        .iter()
        .enumerate()
        .filter(|(_, r)| {
            if app.local_log_code_only && !crate::compare::is_code_ext(&r.rel_path) {
                return false;
            }
            if !app.local_log_scope.is_empty() {
                let seg = r.rel_path.trim_start_matches('/');
                let top = if let Some((first, _)) = seg.split_once('/') {
                    first
                } else {
                    "(root)"
                };
                if top != app.local_log_scope {
                    return false;
                }
            }
            if !search_q.is_empty() {
                let m_path = r.rel_path.to_ascii_lowercase().contains(&search_q);
                let m_sum = r.summary.to_ascii_lowercase().contains(&search_q);
                let m_user = r.user_name.to_ascii_lowercase().contains(&search_q);
                let m_act = r.action.to_ascii_lowercase().contains(&search_q);
                if !(m_path || m_sum || m_user || m_act) {
                    return false;
                }
            }
            true
        })
        .map(|(i, _)| i)
        .collect();

    let total = filtered_indices.len();
    let total_pages = if total == 0 {
        1
    } else {
        (total - 1) / PAGE_SIZE + 1
    };
    if app.local_log_page >= total_pages {
        app.local_log_page = total_pages - 1;
    }
    let start = app.local_log_page * PAGE_SIZE;
    let end = (start + PAGE_SIZE).min(total);
    let page_indices = &filtered_indices[start..end];
    let row_count = page_indices.len();

    let list_h = (bui.available_height() - 32.0).max(100.0);
    bui.spacing_mut().item_spacing.y = 0.0;
    ScrollArea::vertical()
        .id_salt("p4_local_edit_log_scroll")
        .max_height(list_h)
        .auto_shrink([false, false])
        .show_rows(bui, 38.0, row_count.max(1), |ui, range| {
            if row_count == 0 {
                egui::Frame::new()
                    .inner_margin(egui::Margin::symmetric(10, 10))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new("No local edits logged matching current filters.")
                                .size(10.5)
                                .color(theme::MUTED),
                        );
                    });
                return;
            }
            for vis_i in range {
                let r = &app.local_logs[page_indices[vis_i]];
                let is_sel = app.selected_local_log_id == Some(r.id);
                let (rrect, resp) = ui.allocate_exact_size(
                    Vec2::new(ui.available_width(), 38.0),
                    egui::Sense::click(),
                );
                workspace_shell::paint_floating_table_row(ui, rrect, is_sel, resp.hovered());
                let mut rui =
                    ui.new_child(UiBuilder::new().max_rect(rrect.shrink2(Vec2::new(8.0, 3.0))));
                rui.spacing_mut().item_spacing = Vec2::new(6.0, 2.0);
                rui.vertical(|ui| {
                    let row_w = ui.available_width();
                    let ts_w = 112.0;
                    let line1_left_w = (row_w - ts_w - 6.0).max(60.0);
                    ui.horizontal(|ui| {
                        ui.allocate_ui_with_layout(
                            Vec2::new(line1_left_w, 16.0),
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                let acol = match r.action.as_str() {
                                    "inline_save" => theme::ADDED,
                                    "p4_delete" | "p4_revert" => theme::ERROR,
                                    "p4_submit" | "p4_shelve" => theme::ACCENT,
                                    _ => theme::WARN,
                                };
                                ui.label(
                                    RichText::new(&r.action)
                                        .monospace()
                                        .strong()
                                        .size(9.5)
                                        .color(acol),
                                );
                                let fname = r.rel_path.rsplit('/').next().unwrap_or(&r.rel_path);
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(fname)
                                            .strong()
                                            .size(11.0)
                                            .color(theme::TEXT),
                                    )
                                    .truncate(),
                                );
                            },
                        );
                        ui.allocate_ui_with_layout(
                            Vec2::new(ts_w, 16.0),
                            egui::Layout::right_to_left(egui::Align::Center),
                            |ui| {
                                ui.label(
                                    RichText::new(format!("{} {}", r.date_str, r.time_str))
                                        .monospace()
                                        .size(9.0)
                                        .color(theme::MUTED),
                                );
                            },
                        );
                    });
                    let right_w = (if r.size_bytes > 0 { 52.0 } else { 0.0 })
                        + (if r.has_diff { 40.0 } else { 0.0 });
                    let line2_left_w = (row_w - right_w - if right_w > 0.0 { 6.0 } else { 0.0 }).max(60.0);
                    ui.horizontal(|ui| {
                        let proj_name = r
                            .project_root
                            .trim_end_matches('/')
                            .rsplit('/')
                            .next()
                            .unwrap_or(&r.project_root);
                        let mut parts = Vec::new();
                        if app.local_log_all_projects && !proj_name.is_empty() {
                            parts.push(proj_name.to_string());
                        }
                        if !r.user_name.is_empty() {
                            parts.push(format!("@{}", r.user_name));
                        }
                        parts.push(r.rel_path.clone());
                        if !r.summary.is_empty() {
                            parts.push(r.summary.clone());
                        }
                        let sub = parts.join(" • ");
                        ui.allocate_ui_with_layout(
                            Vec2::new(line2_left_w, 14.0),
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(sub)
                                            .monospace()
                                            .size(9.5)
                                            .color(theme::MUTED),
                                    )
                                    .truncate(),
                                );
                            },
                        );
                        if right_w > 0.0 {
                            ui.allocate_ui_with_layout(
                                Vec2::new(right_w, 14.0),
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.spacing_mut().item_spacing.x = 4.0;
                                    if r.size_bytes > 0 {
                                        ui.label(
                                            RichText::new(crate::vcs_p4::format_size_bytes(
                                                r.size_bytes,
                                            ))
                                            .monospace()
                                            .size(9.0)
                                            .color(theme::MUTED),
                                        );
                                    }
                                    if r.has_diff {
                                        theme::badge(ui, "DIFF", theme::ADDED, theme::ADDED_BG);
                                    }
                                },
                            );
                        }
                    });
                });
                if resp.clicked() {
                    pick_row = Some(r.clone());
                }
            }
        });

    // Flush pagination footer bar
    egui::Frame::new()
        .fill(theme::PANEL)
        .stroke(egui::Stroke::new(1.0_f32, theme::BORDER))
        .inner_margin(egui::Margin::symmetric(8, 4))
        .show(bui, |ui| {
            ui.set_width(ui.available_width());
            let rw = ui.available_width();
            ui.allocate_ui_with_layout(
                Vec2::new(rw, 22.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    let info = if total == 0 {
                        "0 entries".to_string()
                    } else {
                        format!("{}–{} / {}", start + 1, end, total)
                    };
                    ui.label(
                        RichText::new(info)
                            .monospace()
                            .size(10.0)
                            .color(theme::MUTED),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        let can_next = app.local_log_page + 1 < total_pages;
                        if ui
                            .add_enabled(
                                can_next,
                                egui::Button::new(RichText::new("Next →").size(10.0)),
                            )
                            .clicked()
                        {
                            app.local_log_page += 1;
                        }
                        ui.label(
                            RichText::new(format!(
                                "Page {} / {}",
                                app.local_log_page + 1,
                                total_pages
                            ))
                            .monospace()
                            .size(10.0)
                            .color(theme::TEXT),
                        );
                        let can_prev = app.local_log_page > 0;
                        if ui
                            .add_enabled(
                                can_prev,
                                egui::Button::new(RichText::new("← Prev").size(10.0)),
                            )
                            .clicked()
                        {
                            app.local_log_page = app.local_log_page.saturating_sub(1);
                        }
                    });
                },
            );
        });

    if let Some(row) = pick_row {
        app.load_local_log_diff(row);
    }
}

pub(super) fn show_activity_page(app: &mut VersioningApp, ui: &mut egui::Ui) {
    let (left_rect, right_rect) = workspace_shell::render_split_pane(
        ui,
        "activity_page_split",
        &mut app.p4_split_ratio,
        260.0,
    );

    // Flush left pane (matches left_pane.rs)
    let mut left_ui = ui.new_child(UiBuilder::new().max_rect(left_rect));
    left_ui.set_clip_rect(left_rect);
    left_ui.spacing_mut().item_spacing = Vec2::new(0.0, 0.0);
    render_local_edit_log(app, &mut left_ui);

    // Right pane: entry details + Unified / Side-by-Side historical diff viewer
    let mut right_ui = ui.new_child(UiBuilder::new().max_rect(right_rect));
    right_ui.set_clip_rect(right_rect);
    let selected = app
        .selected_local_log_id
        .and_then(|id| app.local_logs.iter().find(|r| r.id == id).cloned());

    egui::Frame::new()
        .fill(theme::SIDEBAR)
        .stroke(egui::Stroke::new(1.0_f32, theme::BORDER))
        .inner_margin(egui::Margin::symmetric(12, 8))
        .show(&mut right_ui, |ui| {
            ui.set_width(ui.available_width());
            if let Some(ref row) = selected {
                ui.horizontal(|ui| {
                    ui.add(
                        egui::Label::new(
                            RichText::new(&row.rel_path)
                                .monospace()
                                .strong()
                                .size(12.0)
                                .color(theme::TEXT),
                        )
                        .truncate(),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let uni_act = app.diff_mode == DiffMode::Unified;
                        if ui.selectable_label(uni_act, "Unified").clicked() {
                            app.diff_mode = DiffMode::Unified;
                        }
                        if ui.selectable_label(!uni_act, "Split").clicked() {
                            app.diff_mode = DiffMode::SideBySide;
                        }
                    });
                });
                ui.horizontal_wrapped(|ui| {
                    let who = if row.user_name.is_empty() {
                        "local".to_string()
                    } else {
                        format!("@{}", row.user_name)
                    };
                    let proj = row
                        .project_root
                        .trim_end_matches('/')
                        .rsplit('/')
                        .next()
                        .unwrap_or(&row.project_root);
                    ui.label(
                        RichText::new(format!(
                            "{} {}  •  {}  •  {}  •  {}  •  {}",
                            row.date_str, row.time_str, proj, who, row.action, row.source
                        ))
                        .monospace()
                        .size(10.0)
                        .color(theme::MUTED),
                    );
                    let base_root = if row.project_root.trim().is_empty() {
                        app.p4_config.workspace_dir.trim()
                    } else {
                        row.project_root.trim()
                    };
                    let full = std::path::Path::new(base_root).join(&row.rel_path);
                    if ui.small_button("Edit Inline").clicked() && full.is_file() {
                        app.open_inline_editor(full.clone());
                        app.page = crate::app::Page::Perforce;
                        app.p4_right_tab = P4RightTab::Edit;
                    }
                    if ui.small_button("Open in Explorer").clicked() {
                        crate::editors::reveal_in_explorer(&full);
                    }
                });
            } else {
                ui.label(
                    RichText::new("Select an edit log entry on the left to inspect its diff.")
                        .size(11.5)
                        .color(theme::MUTED),
                );
            }
        });

    let body_top = right_ui.cursor().top();
    let body_rect =
        egui::Rect::from_min_max(egui::Pos2::new(right_rect.min.x, body_top), right_rect.max);
    let mut bui = ui.new_child(UiBuilder::new().max_rect(body_rect));
    bui.set_clip_rect(body_rect);
    if app.p4_diff_busy {
        bui.centered_and_justified(|ui| {
            ui.add(egui::Spinner::new().color(theme::ACCENT));
        });
    } else if let Some(ref err) = app.p4_diff_error {
        bui.label(
            RichText::new(err)
                .monospace()
                .size(11.0)
                .color(theme::ERROR),
        );
    } else if let Some(ref diff) = app.p4_file_diff {
        let mode = app.diff_mode;
        let hunks_only = app.diff_hunks_only;
        let inner_w = body_rect.width();
        let pending_scroll = app.pending_diff_scroll_y.take();
        crate::ui::compare_view::render_diff_body_with_sources(
            &mut bui,
            diff,
            mode,
            hunks_only,
            inner_w,
            pending_scroll,
            "BEFORE",
            "Snapshot",
            "SQLite history",
            "AFTER",
            "Saved",
            "Local edit",
        );
    } else {
        bui.centered_and_justified(|ui| {
            ui.label(
                RichText::new("SQLite Activity Tracker\nSave in Inline Editor, run P4 actions, or click 'Scan Now'.")
                    .size(12.0)
                    .color(theme::MUTED),
            );
        });
    }
}
