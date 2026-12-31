use super::*;

pub(super) fn render_p4_left_pane(
    app: &mut VersioningApp,
    parent_ui: &mut egui::Ui,
    rect: egui::Rect,
    visible_items: &[&P4RowItem],
    scope_pills: &[(String, usize)],
    sub_scope_pills: &[(String, usize)],
    counts: (usize, usize, usize, usize),
) {
    let mut child = parent_ui.new_child(UiBuilder::new().max_rect(rect));
    child.set_clip_rect(rect);
    let ui = &mut child;

    let (mod_cnt, add_cnt, del_cnt, total_cnt) = counts;
    let cl_cnt = app.p4_snapshot.as_ref().map(|s| s.changes.len()).unwrap_or(0);

    let mut do_scan = false;
    let mut do_cancel = false;

    egui::Frame::new()
        .fill(theme::PANEL)
        .stroke(egui::Stroke::new(1.0_f32, theme::BORDER))
        .inner_margin(egui::Margin::symmetric(8, 6))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            // Row 1: Search + [List | Browse] toggle + Play/Stop
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let (srect, _) = ui.allocate_exact_size(Vec2::splat(13.0), egui::Sense::hover());
                icons::paint(ui.painter(), srect, Icon::Search, theme::MUTED);
                let sw = (ui.available_width() - 86.0).max(48.0);
                ui.add_sized(
                    Vec2::new(sw, 22.0),
                    egui::TextEdit::singleline(&mut app.p4_files_search).hint_text("Filter... (Ctrl+F)"),
                );
                let is_list = app.p4_flat_view;
                if icons::button(ui, Icon::All, Vec2::splat(22.0), is_list, false, "Flat list").clicked() {
                    app.p4_flat_view = true;
                }
                if icons::button(ui, Icon::Folder, Vec2::splat(22.0), !is_list, false, "Folder tree").clicked() {
                    app.p4_flat_view = false;
                }
                if app.p4_status_busy || app.p4_silent_busy {
                    if icons::button(ui, Icon::Stop, Vec2::splat(22.0), true, false, "Stop P4 scan").clicked() {
                        do_cancel = true;
                    }
                } else if icons::button(ui, Icon::Refresh, Vec2::splat(22.0), false, true, "Scan / Refresh P4").clicked() {
                    if app.p4_tab == P4SubTab::Storage {
                        app.refresh_p4_folder_drill();
                    } else {
                        app.p4_tab = P4SubTab::Pending;
                        app.scan_p4_changed_force();
                    }
                }
            });
            ui.add_space(5.0);
            // Row 2: Crisp icon-only sub-tabs
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                for (tab, icon, tip) in [
                    (P4SubTab::Pending, Icon::Changed, format!("Changed ({total_cnt})")),
                    (P4SubTab::Storage, Icon::Folder, "Workspace & Disk Size".to_string()),
                    (P4SubTab::Depot, Icon::Depot, "Depot browser".to_string()),
                    (P4SubTab::Team, Icon::Team, "Team activity & workspaces".to_string()),
                    (P4SubTab::Changes, Icon::History, format!("History ({cl_cnt})")),
                    (P4SubTab::Info, Icon::Info, "Server info & DEV log".to_string()),
                ] {
                    let act = app.p4_tab == tab;
                    if icons::button(ui, icon, Vec2::splat(24.0), act, false, &tip).clicked() {
                        app.p4_tab = tab;
                        if tab == P4SubTab::Storage && app.p4_storage_stats.is_empty() && !app.p4_health_busy {
                            app.refresh_p4_health();
                        } else if tab == P4SubTab::Depot && !app.p4_depot_tree_cache.contains_key("//") && !app.p4_depot_loading_nodes.contains("//") {
                            app.init_p4_depot_tree();
                        } else if tab == P4SubTab::Team && app.p4_team_opened.is_empty() && !app.p4_team_busy {
                            app.load_p4_team();
                        }
                    }
                }
            });

            // Row 3 (when on Changed tab): Exact mirror of Local Compare filter pills!
            if app.p4_tab == P4SubTab::Pending {
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(3.0, 3.0);
                    for (f, label, col, tip) in [
                        (CompareFilter::Modified, format!("M {mod_cnt}"), theme::MODIFIED, "Modified"),
                        (CompareFilter::OnlyRight, format!("+{add_cnt}"), theme::ADDED, "Added"),
                        (CompareFilter::OnlyLeft, format!("-{del_cnt}"), theme::ERROR, "Deleted / Missing"),
                        (CompareFilter::Changed, format!("All {total_cnt}"), theme::ACCENT, "All changed"),
                    ] {
                        let act = app.p4_status_filter == f;
                        let fill = if act {
                            Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 44)
                        } else {
                            theme::SIDEBAR
                        };
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new(label)
                                        .monospace()
                                        .size(10.5)
                                        .color(if act { col } else { theme::MUTED }),
                                )
                                .fill(fill)
                                .stroke(egui::Stroke::new(1.0_f32, if act { col } else { theme::BORDER }))
                                .corner_radius(egui::CornerRadius::same(4))
                                .min_size(Vec2::new(0.0, 22.0)),
                            )
                            .on_hover_text(tip)
                            .clicked()
                        {
                            app.p4_status_filter = f;
                            app.p4_active_scope.clear();
                        }
                    }
                    ui.separator();
                    if icons::button(ui, Icon::Code, Vec2::splat(22.0), app.p4_code_only, false, "Code only").clicked() {
                        app.p4_code_only = !app.p4_code_only;
                    }
                    if icons::button(ui, Icon::Size, Vec2::splat(22.0), app.show_file_sizes, false, "Show file sizes (KB/MB)").clicked() {
                        app.show_file_sizes = !app.show_file_sizes;
                        app.save_config();
                    }
                    if icons::button(ui, Icon::SortSize, Vec2::splat(22.0), app.sort_by_size, false, "Sort largest files first").clicked() {
                        app.sort_by_size = !app.sort_by_size;
                        app.p4_cache_dirty = true;
                    }
                    ui.separator();
                    let (proj_tot, eng_tot, all_tot) = app.p4_target_totals;
                    let proj_lbl = if app.p4_detected_game_dirs.len() == 1 {
                        app.p4_detected_game_dirs[0].clone()
                    } else {
                        "Project".to_string()
                    };
                    for (target, icon, tip) in [
                        (ScopeTarget::Project, Icon::Project, format!("{proj_lbl} ({})", fmt_compact(proj_tot))),
                        (ScopeTarget::Engine, Icon::Engine, format!("Engine ({})", fmt_compact(eng_tot))),
                        (ScopeTarget::All, Icon::All, format!("All ({})", fmt_compact(all_tot))),
                    ] {
                        let act = app.p4_target == target;
                        if icons::button(ui, icon, Vec2::splat(22.0), act, false, &tip).clicked() {
                            app.p4_target = target;
                            app.p4_game_only = target == ScopeTarget::Project;
                            app.p4_active_scope.clear();
                            app.p4_active_sub_scope.clear();
                            app.p4_cache_dirty = true;
                            if app.p4_status_lines.is_empty() {
                                do_scan = true;
                            } else if target == ScopeTarget::Project && app.p4_status_filter == CompareFilter::Modified {
                                app.p4_status_filter = CompareFilter::Changed;
                            }
                        }
                    }
                });
            }
        });

    if do_scan {
        app.scan_p4_changed();
    }
    if do_cancel {
        app.p4_status_cancel.store(true, Ordering::Relaxed);
    }

    // Row 4: Dynamic Scope Pills (when > 1 top-level folder exists)
    if app.p4_tab == P4SubTab::Pending && scope_pills.len() > 1 {
        let mut pick_scope: Option<String> = None;
        let active_s = app.p4_active_scope.clone();
        egui::Frame::new()
            .fill(theme::SIDEBAR)
            .inner_margin(egui::Margin::symmetric(8, 4))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(4.0, 3.0);
                    let sum: usize = scope_pills.iter().map(|(_, c)| *c).sum();
                    let all_act = active_s.is_empty();
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new(format!("All ({sum})"))
                                    .size(10.5)
                                    .color(if all_act { theme::ACCENT } else { theme::MUTED }),
                            )
                            .fill(if all_act { theme::MODIFIED_BG } else { theme::PANEL })
                            .stroke(egui::Stroke::new(1.0_f32, if all_act { theme::ACCENT } else { theme::BORDER }))
                            .corner_radius(egui::CornerRadius::same(10)),
                        )
                        .clicked()
                    {
                        pick_scope = Some(String::new());
                    }
                    for (name, cnt) in scope_pills.iter().take(8) {
                        let is_act = active_s == *name;
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new(format!("{name} ({cnt})"))
                                        .size(10.5)
                                        .color(if is_act { theme::ACCENT } else { theme::TEXT }),
                                )
                                .fill(if is_act { theme::MODIFIED_BG } else { theme::PANEL })
                                .stroke(egui::Stroke::new(1.0_f32, if is_act { theme::ACCENT } else { theme::BORDER }))
                                .corner_radius(egui::CornerRadius::same(10)),
                            )
                            .clicked()
                        {
                            pick_scope = Some(if is_act { String::new() } else { name.clone() });
                        }
                    }
                });
            });
        if let Some(s) = pick_scope {
            app.p4_active_scope = s;
            app.p4_active_sub_scope.clear();
        }
    }

    // Sub-scope pills when a top scope is selected (matching Local Compare 1:1)
    if app.p4_tab == P4SubTab::Pending && !app.p4_active_scope.is_empty() && sub_scope_pills.len() > 1 {
        let mut pick_sub: Option<String> = None;
        let active_sub = app.p4_active_sub_scope.clone();
        egui::Frame::new()
            .fill(theme::BG)
            .inner_margin(egui::Margin::symmetric(8, 3))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(4.0, 2.0);
                    let all_act = active_sub.is_empty();
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new("All")
                                    .size(10.0)
                                    .color(if all_act { theme::ACCENT } else { theme::MUTED }),
                            )
                            .fill(if all_act { theme::MODIFIED_BG } else { theme::SIDEBAR })
                            .stroke(egui::Stroke::new(1.0_f32, if all_act { theme::ACCENT } else { theme::BORDER }))
                            .corner_radius(egui::CornerRadius::same(8)),
                        )
                        .clicked()
                    {
                        pick_sub = Some(String::new());
                    }
                    for (name, cnt) in sub_scope_pills.iter().take(8) {
                        let is_act = active_sub == *name;
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new(format!("{name} ({cnt})"))
                                        .size(10.0)
                                        .color(if is_act { theme::ACCENT } else { theme::TEXT }),
                                )
                                .fill(if is_act { theme::MODIFIED_BG } else { theme::SIDEBAR })
                                .stroke(egui::Stroke::new(1.0_f32, if is_act { theme::ACCENT } else { theme::BORDER }))
                                .corner_radius(egui::CornerRadius::same(8)),
                            )
                            .clicked()
                        {
                            pick_sub = Some(if is_act { String::new() } else { name.clone() });
                        }
                    }
                });
            });
        if let Some(s) = pick_sub {
            app.p4_active_sub_scope = s;
        }
    }

    ui.separator();

    let body_top = ui.cursor().top();
    let footer_h = if app.p4_tab == P4SubTab::Pending { 24.0 } else { 0.0 };
    let select_bar_h = if app.p4_tab == P4SubTab::Pending && !visible_items.is_empty() { 26.0 } else { 0.0 };
    let show_commit_dock = app.p4_tab == P4SubTab::Pending && app.p4_dev_mode;
    let avail_for_body_and_dock = (rect.max.y - footer_h - body_top - select_bar_h).max(120.0);
    let max_dock_h = (avail_for_body_and_dock - 120.0).max(136.0);
    let dock_h = if show_commit_dock {
        app.p4_commit_panel_h.clamp(136.0, max_dock_h)
    } else {
        0.0
    };
    let splitter_h = if show_commit_dock { 5.0 } else { 0.0 };
    let list_top = body_top + select_bar_h;
    if select_bar_h > 0.0 {
        let sb_rect = egui::Rect::from_min_max(
            egui::Pos2::new(rect.min.x, body_top),
            egui::Pos2::new(rect.max.x, list_top),
        );
        let mut sbi = ui.new_child(UiBuilder::new().max_rect(sb_rect));
        sbi.painter().rect_filled(sb_rect, egui::CornerRadius::ZERO, Color32::from_rgb(0x13, 0x17, 0x1f));
        sbi.painter().line_segment(
            [sb_rect.left_bottom(), sb_rect.right_bottom()],
            egui::Stroke::new(1.0_f32, theme::BORDER),
        );
        let vis_checked = app.p4_checked_count(visible_items.len());
        let mut all_checked = !visible_items.is_empty() && app.p4_select_all_mode && app.p4_unchecked_files.is_empty();
        let inner_sb = sb_rect.shrink2(Vec2::new(8.0, 2.0));
        let mut sbh = sbi.new_child(UiBuilder::new().max_rect(inner_sb));
        sbh.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            if ui.checkbox(&mut all_checked, RichText::new("Select All").size(10.5)).changed() {
                app.set_p4_select_all(all_checked);
            }
            ui.label(
                RichText::new(format!("{vis_checked}/{} selected", visible_items.len()))
                    .monospace()
                    .size(10.0)
                    .color(if vis_checked > 0 { theme::ACCENT } else { theme::MUTED }),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                if ui.small_button("Preview").on_hover_text("Dry-run preview for selected files").clicked() {
                    app.p4_pending_preview_open = Some(true);
                }
                if vis_checked > 0 && ui.small_button("Clear").clicked() {
                    app.set_p4_select_all(false);
                }
            });
        });
    }
    let body_bottom = (rect.max.y - footer_h - dock_h - splitter_h).max(list_top + 40.0);
    let body_rect = egui::Rect::from_min_max(
        egui::Pos2::new(rect.min.x, list_top),
        egui::Pos2::new(rect.max.x, body_bottom),
    );
    let mut bui = ui.new_child(UiBuilder::new().max_rect(body_rect));
    bui.set_clip_rect(body_rect);

    match app.p4_tab {
        P4SubTab::Pending => render_p4_changed_list(app, &mut bui, visible_items),
        P4SubTab::Storage | P4SubTab::Files => render_p4_storage_left(app, &mut bui),
        P4SubTab::Depot => render_p4_depot_browser(app, &mut bui),
        P4SubTab::Team => render_p4_team(app, &mut bui),
        P4SubTab::Changes => render_p4_history(app, &mut bui),
        P4SubTab::Info => render_p4_info(app, &mut bui),
    }

    if show_commit_dock {
        let split_rect = egui::Rect::from_min_max(
            egui::Pos2::new(rect.min.x, body_rect.max.y),
            egui::Pos2::new(rect.max.x, body_rect.max.y + splitter_h),
        );
        let split_resp = ui.interact(
            split_rect,
            egui::Id::new("p4_commit_dock_splitter"),
            egui::Sense::click_and_drag(),
        );
        if split_resp.hovered() || split_resp.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
        }
        if split_resp.dragged() {
            app.p4_commit_panel_h = (app.p4_commit_panel_h - split_resp.drag_delta().y)
                .clamp(136.0, max_dock_h);
        }
        if split_resp.double_clicked() {
            app.p4_commit_panel_h = 178.0;
        }
        let s_col = if split_resp.hovered() || split_resp.dragged() {
            theme::WARN
        } else {
            Color32::from_rgba_unmultiplied(251, 191, 36, 95)
        };
        ui.painter().rect_filled(split_rect, egui::CornerRadius::ZERO, Color32::from_rgb(0x11, 0x13, 0x18));
        ui.painter().line_segment(
            [split_rect.left_center(), split_rect.right_center()],
            egui::Stroke::new(1.0_f32, s_col),
        );

        let dock_rect = egui::Rect::from_min_max(
            egui::Pos2::new(rect.min.x, split_rect.max.y),
            egui::Pos2::new(rect.max.x, rect.max.y - footer_h),
        );
        render_p4_commit_dock(app, ui, dock_rect, visible_items.len());
    }

    if app.p4_tab == P4SubTab::Pending {
        let footer_rect = egui::Rect::from_min_max(
            egui::Pos2::new(rect.min.x, rect.max.y - footer_h),
            rect.max,
        );
        let mut fui = ui.new_child(UiBuilder::new().max_rect(footer_rect));
        fui.set_clip_rect(footer_rect);
        fui.painter().rect_filled(footer_rect, egui::CornerRadius::ZERO, theme::PANEL);
        fui.painter().line_segment(
            [footer_rect.left_top(), footer_rect.right_top()],
            egui::Stroke::new(1.0_f32, theme::BORDER),
        );
        let inner_fr = footer_rect.shrink2(Vec2::new(8.0, 2.0));
        let mut fri = fui.new_child(UiBuilder::new().max_rect(inner_fr));
        let rev_cnt = app.reviewed_files.len();
        fri.horizontal_centered(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                if icons::button(ui, Icon::EyeOff, Vec2::splat(18.0), app.hide_reviewed, false, "Hide reviewed").clicked() {
                    app.hide_reviewed = !app.hide_reviewed;
                }
                if !visible_items.is_empty()
                    && icons::button(ui, Icon::Copy, Vec2::splat(18.0), false, false, "Copy P4 file list (Markdown)").clicked()
                {
                    let lines: Vec<String> = visible_items
                        .iter()
                        .map(|it| format!("- [{}] {}", it.tag, it.rel_path))
                        .collect();
                    let count = lines.len();
                    ui.ctx().copy_text(lines.join("\n"));
                    app.status_banner = format!("Copied {count} files to clipboard");
                }
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!("{} • {rev_cnt}", visible_items.len()))
                            .monospace()
                            .size(10.0)
                            .color(if rev_cnt > 0 { theme::ADDED } else { theme::MUTED }),
                    );
                });
            });
        });
    }
}

pub(super) fn render_p4_commit_dock(app: &mut VersioningApp, ui: &mut egui::Ui, rect: egui::Rect, visible_len: usize) {
    let mut dui = ui.new_child(UiBuilder::new().max_rect(rect));
    dui.set_clip_rect(rect);
    dui.painter()
        .rect_filled(rect, egui::CornerRadius::ZERO, Color32::from_rgb(0x16, 0x19, 0x20));

    let opened_cnt = app.p4_snapshot.as_ref().map(|s| s.opened.len()).unwrap_or(0);
    let checked_cnt = app.p4_checked_count(visible_len);
    let user_initial = app
        .p4_config
        .user
        .trim()
        .chars()
        .next()
        .map(|c| c.to_ascii_uppercase().to_string())
        .unwrap_or_else(|| "U".to_string());
    let target_name = app
        .p4_snapshot
        .as_ref()
        .and_then(|s| s.info.get("Client stream").map(String::as_str))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| app.p4_config.client.trim());
    let target_short = target_name.rsplit('/').next().unwrap_or(target_name);
    let busy = app.p4_busy || app.p4_write_busy;

    let inner = rect.shrink2(Vec2::new(10.0, 8.0));
    let mut iui = dui.new_child(UiBuilder::new().max_rect(inner));
    iui.spacing_mut().item_spacing.y = 6.0;

    // Row 1: User avatar + Summary input + Auto-Draft
    let mut do_auto_draft = false;
    iui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let (av_rect, _) = ui.allocate_exact_size(Vec2::splat(24.0), egui::Sense::hover());
        ui.painter()
            .circle_filled(av_rect.center(), 12.0, Color32::from_rgb(0x25, 0x63, 0xeb));
        ui.painter().text(
            av_rect.center(),
            egui::Align2::CENTER_CENTER,
            &user_initial,
            egui::FontId::proportional(11.5),
            Color32::WHITE,
        );
        let input_w = (ui.available_width() - 72.0).max(80.0);
        ui.add_enabled(
            !busy,
            egui::TextEdit::singleline(&mut app.p4_submit_summary)
                .hint_text("Summary (required)")
                .desired_width(input_w),
        );
        if ui
            .add_enabled(
                !busy,
                egui::Button::new(RichText::new("Auto-Draft").size(10.0).color(theme::ACCENT))
                    .fill(Color32::from_rgb(0x1b, 0x24, 0x33))
                    .stroke(egui::Stroke::new(1.0_f32, theme::BORDER))
                    .corner_radius(egui::CornerRadius::same(4))
                    .min_size(Vec2::new(62.0, 22.0)),
            )
            .on_hover_text("Auto-generate summary from currently opened files")
            .clicked()
        {
            do_auto_draft = true;
        }
    });
    if do_auto_draft {
        let draft = app.build_smart_cl_summary();
        let mut lines = draft.lines();
        if let Some(first) = lines.next() {
            app.p4_submit_summary = first.trim().to_string();
            let rest: Vec<&str> = lines.collect();
            if !rest.is_empty() {
                app.p4_submit_desc = rest.join("\n").trim().to_string();
            }
        }
    }

    // Row 2: Optional description textarea
    iui.add_enabled(
        !busy,
        egui::TextEdit::multiline(&mut app.p4_submit_desc)
            .hint_text("Description (optional)")
            .desired_rows(2)
            .desired_width(f32::INFINITY),
    );

    // Row 3: Primary CTA (Submit N files / Reconcile)
    let btn_h = 30.0;
    let btn_w = iui.available_width();
    let (cta_rect, cta_resp) = iui.allocate_exact_size(Vec2::new(btn_w, btn_h), egui::Sense::click());
    if cta_resp.hovered() && !busy {
        iui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let cta_bg = if busy {
        Color32::from_rgb(0x23, 0x28, 0x33)
    } else if opened_cnt > 0 {
        if cta_resp.hovered() {
            Color32::from_rgb(0x1d, 0x4e, 0xd8)
        } else {
            Color32::from_rgb(0x25, 0x63, 0xeb)
        }
    } else if cta_resp.hovered() {
        Color32::from_rgb(0x2c, 0x32, 0x3e)
    } else {
        Color32::from_rgb(0x22, 0x27, 0x31)
    };
    iui.painter().rect_filled(cta_rect, egui::CornerRadius::same(6), cta_bg);
    if opened_cnt == 0 {
        iui.painter().rect_stroke(
            cta_rect,
            egui::CornerRadius::same(6),
            egui::Stroke::new(1.0_f32, theme::BORDER),
            egui::StrokeKind::Inside,
        );
    }
    let cta_text = if checked_cnt > 0 {
        format!("Review & Upload ({checked_cnt})")
    } else if opened_cnt > 0 {
        if target_short.is_empty() {
            format!("Review & Submit ({opened_cnt})")
        } else {
            format!("Submit {opened_cnt} to {target_short}")
        }
    } else {
        "Preview Upload (Dry Run)".to_string()
    };
    let cta_fg = if busy { theme::MUTED } else { Color32::WHITE };
    let cta_icon = if checked_cnt > 0 || opened_cnt > 0 { Icon::Upload } else { Icon::Search };
    let ir = egui::Rect::from_center_size(
        egui::Pos2::new(cta_rect.left() + 18.0, cta_rect.center().y),
        Vec2::splat(13.0),
    );
    icons::paint(iui.painter(), ir, cta_icon, cta_fg);
    iui.painter().text(
        cta_rect.center() + Vec2::new(8.0, 0.0),
        egui::Align2::CENTER_CENTER,
        cta_text,
        egui::FontId::proportional(11.5),
        cta_fg,
    );
    if cta_resp.clicked() && !busy {
        if checked_cnt > 0 || opened_cnt > 0 {
            app.p4_pending_preview_open = Some(false);
        } else {
            app.p4_pending_preview_open = Some(true);
        }
    }

    // Row 4: Three compact secondary buttons (Dry Run | Shelve | Conflicts)
    iui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        let third = ((ui.available_width() - 10.0) / 3.0).max(56.0);
        if ui
            .add_enabled(
                !busy,
                egui::Button::new(RichText::new("Dry Run").size(10.5).color(theme::ACCENT))
                    .fill(Color32::from_rgb(0x16, 0x22, 0x33))
                    .stroke(egui::Stroke::new(1.0_f32, theme::BORDER))
                    .corner_radius(egui::CornerRadius::same(5))
                    .min_size(Vec2::new(third, 24.0)),
            )
            .on_hover_text("Preview upload plan & network ETA without uploading")
            .clicked()
        {
            app.p4_pending_preview_open = Some(true);
        }
        let shelve_btn = egui::Button::new(
            RichText::new("Shelve").size(10.5).color(if opened_cnt > 0 && !busy {
                theme::TEXT
            } else {
                theme::MUTED
            }),
        )
        .fill(Color32::from_rgb(0x21, 0x25, 0x2d))
        .stroke(egui::Stroke::new(1.0_f32, theme::BORDER))
        .corner_radius(egui::CornerRadius::same(5))
        .min_size(Vec2::new(third, 24.0));
        if ui
            .add_enabled(opened_cnt > 0 && !busy, shelve_btn)
            .on_hover_text("Save changes as a draft shelf on the server (p4 shelve)")
            .clicked()
        {
            app.run_p4_write("p4 shelve".into(), |cfg, dev| {
                crate::vcs_p4::p4_shelve(&cfg, dev)
            });
        }
        let conflict_btn = egui::Button::new(
            RichText::new("Conflicts").size(10.5).color(theme::TEXT),
        )
        .fill(Color32::from_rgb(0x21, 0x25, 0x2d))
        .stroke(egui::Stroke::new(1.0_f32, theme::BORDER))
        .corner_radius(egui::CornerRadius::same(5))
        .min_size(Vec2::new(third, 24.0));
        if ui
            .add_enabled(!busy, conflict_btn)
            .on_hover_text("Check resolve conflicts before submitting (p4 resolve -n)")
            .clicked()
        {
            app.preview_p4_resolve(String::new());
        }
    });
}


pub(super) fn render_p4_storage_left(app: &mut VersioningApp, bui: &mut egui::Ui) {
    let ws_root = app.p4_config.workspace_dir.trim().to_string();
    let active_dir = app.p4_folder_drill_path.clone();
    let source: Vec<crate::vcs_p4::StorageFolderStat> = if let Some(ref d) = active_dir {
        app.p4_folder_drill_cache.get(d).cloned().unwrap_or_default()
    } else {
        app.p4_storage_stats.clone()
    };
    let is_busy = app.p4_health_busy || app.p4_folder_drill_busy;
    let progress = if is_busy {
        let done = app.storage_scan_done.load(Ordering::Relaxed);
        let total = app.storage_scan_total.load(Ordering::Relaxed);
        let elapsed = app.storage_scan_started.map(|t| t.elapsed().as_secs_f32()).unwrap_or(0.0);
        Some((done, total, elapsed))
    } else {
        None
    };
    let out = workspace_shell::render_storage_pane(
        bui,
        "p4_left_storage_list",
        &ws_root,
        active_dir.as_ref(),
        &source,
        &mut app.p4_storage_filter,
        is_busy,
        &app.p4_changed_dir_counts,
        workspace_shell::StorageMode::P4Upload,
        progress,
    );
    if out.do_refresh {
        app.refresh_p4_folder_drill();
    }
    if out.drill_root {
        app.p4_folder_drill_path = None;
        app.p4_storage_search.clear();
        app.p4_storage_filter = 0;
        app.sync_p4_filter_to_folder(None);
        app.p4_file_diff = None;
        app.selected_p4_file = None;
    } else if let Some(d) = out.drill_into {
        app.open_p4_folder_drill(d);
        app.p4_file_diff = None;
        app.selected_p4_file = None;
    }
    if let Some(rel) = out.review_folder {
        app.jump_p4_code_review_folder(&rel);
    }
    if let Some(fp) = out.open_file_diff {
        app.load_p4_diff(fp);
    }
    if let Some(ep) = out.edit_inline_file {
        app.open_inline_editor(ep);
    }
    if let Some(f) = out.checkout_file {
        app.run_p4_write(format!("p4 edit {f}"), move |cfg, dev| {
            crate::vcs_p4::p4_edit(&cfg, dev, &f)
        });
    }
    if let Some((rel, is_dir)) = out.explain_path {
        let ws = std::path::Path::new(app.p4_config.workspace_dir.trim());
        let rules = crate::p4ignore::IgnoreRules::load_from_root_with_children(ws);
        let ex = rules.explain_path(&rel, is_dir);
        app.p4_ignore_test_input = rel.clone();
        app.p4_ignore_explain_result = Some(if ex.ignored {
            format!(
                "IGNORED: `{rel}` matched `{}` ({}:{})",
                ex.matched_rule.unwrap_or_default(),
                ex.source_file,
                ex.line_no
            )
        } else if let Some(rule) = ex.matched_rule {
            format!(
                "TRACKED (negated): `{rel}` matched `{rule}` ({}:{})",
                ex.source_file, ex.line_no
            )
        } else {
            format!("TRACKED: `{rel}` — no .p4ignore rule matched")
        });
    }
    if let Some(rule) = out.add_ignore_rule {
        let r = rule.clone();
        app.run_p4_write(format!("Add .p4ignore rule {r}"), move |cfg, dev| {
            crate::vcs_p4::append_p4ignore_rules(
                std::path::Path::new(cfg.workspace_dir.trim()),
                ".p4ignore.txt",
                dev,
                &[r],
            )
        });
    }
    // Compact .p4ignore Rule Tester
    bui.separator();
    bui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let run_test = ui
            .add_sized(
                Vec2::new((ui.available_width() - 48.0).max(80.0), 20.0),
                egui::TextEdit::singleline(&mut app.p4_ignore_test_input)
                    .hint_text("Test path vs .p4ignore..."),
            )
            .lost_focus()
            && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if run_test || ui.small_button("Test").clicked() {
            let q = app.p4_ignore_test_input.trim().to_string();
            if !q.is_empty() {
                let ws = std::path::Path::new(app.p4_config.workspace_dir.trim());
                let rules = crate::p4ignore::IgnoreRules::load_from_root_with_children(ws);
                let is_dir = q.ends_with('/');
                let ex = rules.explain_path(&q, is_dir);
                app.p4_ignore_explain_result = Some(if ex.ignored {
                    format!("IGNORED: `{q}` matched `{}` ({})", ex.matched_rule.unwrap_or_default(), ex.scope)
                } else if let Some(rule) = ex.matched_rule {
                    format!("TRACKED (negated): `{q}` matched `{rule}` ({})", ex.scope)
                } else {
                    format!("TRACKED: `{q}` — no matching rule")
                });
            }
        }
    });
    if let Some(res) = app.p4_ignore_explain_result.clone() {
        let col = if res.starts_with("IGNORED") { theme::WARN } else { theme::ADDED };
        let mut open_ign = false;
        bui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(&res).monospace().size(9.5).color(col));
            if ui.small_button("Open .p4ignore").clicked() {
                open_ign = true;
            }
        });
        if open_ign {
            let ws = std::path::Path::new(app.p4_config.workspace_dir.trim());
            for f in [".p4ignore.txt", ".p4ignore"] {
                let p = ws.join(f);
                if p.is_file() {
                    app.open_inline_editor(p);
                    break;
                }
            }
        }
    }
}

pub(super) fn render_p4_changed_list(
    app: &mut VersioningApp,
    bui: &mut egui::Ui,
    items: &[&P4RowItem],
) {
    if let Some(ref err) = app.p4_status_error {
        bui.label(RichText::new(err).color(theme::ERROR).size(11.0));
    }
    if items.is_empty() {
        bui.centered_and_justified(|ui| {
            ui.label(
                RichText::new("Click Play to scan P4 vs Local")
                    .color(theme::MUTED)
                    .size(12.0),
            );
        });
        return;
    }

    let row_h = 36.0;
    let selected = app.selected_p4_file.clone();
    let ws_dir = app.p4_config.workspace_dir.trim().to_string();
    let show_sizes = app.show_file_sizes;
    let mut clicked: Option<String> = None;
    let mut toggled_review: Option<String> = None;

    bui.spacing_mut().item_spacing.y = 0.0;
    let mut sa = ScrollArea::vertical()
        .id_salt("p4_gh_changed_list")
        .auto_shrink([false, false]);
    if app.p4_scroll_to_selected {
        if let Some(ref sel) = selected {
            if let Some(pos) = items.iter().position(|it| it.full_path == *sel) {
                let target_y = (pos as f32 * row_h - bui.available_height() * 0.45).max(0.0);
                sa = sa.vertical_scroll_offset(target_y);
            }
        }
        app.p4_scroll_to_selected = false;
    }

    sa.show_rows(bui, row_h, items.len(), |ui, range| {
        ui.spacing_mut().item_spacing.y = 0.0;
        for idx in range {
            let it = items[idx];
            let is_sel = selected.as_deref() == Some(it.full_path.as_str());
            let is_rev = app.is_p4_file_checked(&it.full_path);
            let (rrect, resp) = ui.allocate_exact_size(
                Vec2::new(ui.available_width(), row_h),
                egui::Sense::click(),
            );
            let is_hov = resp.hovered();
            if is_hov {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            let bg = if is_sel {
                Color32::from_rgb(0x18, 0x24, 0x33)
            } else if is_hov {
                Color32::from_rgb(0x18, 0x1E, 0x26)
            } else {
                Color32::TRANSPARENT
            };
            ui.painter().rect_filled(rrect, egui::CornerRadius::ZERO, bg);
            if is_sel {
                ui.painter().rect_filled(
                    egui::Rect::from_min_size(rrect.min, Vec2::new(3.5, rrect.height())),
                    egui::CornerRadius::ZERO,
                    theme::ACCENT,
                );
                let bc = Color32::from_rgba_unmultiplied(172, 209, 255, 145);
                ui.painter().line_segment([rrect.left_top(), rrect.right_top()], egui::Stroke::new(1.0_f32, bc));
                ui.painter().line_segment(
                    [
                        egui::Pos2::new(rrect.left(), rrect.bottom() - 0.5),
                        egui::Pos2::new(rrect.right(), rrect.bottom() - 0.5),
                    ],
                    egui::Stroke::new(1.0_f32, bc),
                );
            } else if is_hov {
                ui.painter().rect_filled(
                    egui::Rect::from_min_size(rrect.min, Vec2::new(2.0, rrect.height())),
                    egui::CornerRadius::ZERO,
                    Color32::from_rgba_unmultiplied(172, 209, 255, 110),
                );
            }

            // Reviewed checkbox
            let cb_rect = egui::Rect::from_center_size(
                egui::Pos2::new(rrect.left() + 14.0, rrect.center().y),
                Vec2::splat(14.0),
            );
            let cb_resp = ui.interact(
                cb_rect.expand(4.0),
                ui.id().with(("p4_rev_cb", idx)),
                egui::Sense::click(),
            );
            ui.painter().rect(
                cb_rect,
                egui::CornerRadius::same(3),
                if is_rev {
                    Color32::from_rgba_unmultiplied(30, 215, 96, 48)
                } else {
                    theme::SIDEBAR
                },
                egui::Stroke::new(1.0_f32, if is_rev { theme::ADDED } else { theme::MUTED }),
                egui::StrokeKind::Inside,
            );
            if is_rev {
                icons::paint_check(ui.painter(), cb_rect.shrink(1.5), theme::ADDED);
            }

            let b_rect = egui::Rect::from_center_size(
                egui::Pos2::new(rrect.left() + 34.0, rrect.center().y),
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
            let right_pad = if show_sizes { 74.0 } else { 8.0 };
            let tr = egui::Rect::from_min_max(
                egui::Pos2::new(rrect.left() + 48.0, rrect.top()),
                egui::Pos2::new((rrect.right() - right_pad).max(rrect.left() + 60.0), rrect.bottom()),
            );
            let cp = ui.painter().with_clip_rect(tr);
            cp.text(
                egui::Pos2::new(tr.left(), tr.top() + 10.0),
                egui::Align2::LEFT_CENTER,
                name,
                egui::FontId::proportional(12.0),
                if is_sel { Color32::WHITE } else if is_rev { theme::MUTED } else { theme::TEXT },
            );
            cp.text(
                egui::Pos2::new(tr.left(), tr.top() + 25.0),
                egui::Align2::LEFT_CENTER,
                dir,
                egui::FontId::monospace(10.0),
                theme::MUTED,
            );
            if show_sizes {
                if let Some(sz) = resolve_p4_local_size(&ws_dir, &it.full_path, &it.rel_path, &mut app.p4_file_size_cache) {
                    let scol = if sz >= 100 * 1024 * 1024 {
                        theme::ERROR
                    } else if sz >= 10 * 1024 * 1024 {
                        theme::WARN
                    } else {
                        theme::MUTED
                    };
                    ui.painter().text(
                        egui::Pos2::new(rrect.right() - 8.0, rrect.top() + 10.0),
                        egui::Align2::RIGHT_CENTER,
                        crate::vcs_p4::format_size_bytes(sz),
                        egui::FontId::monospace(10.0),
                        scol,
                    );
                }
            }

            let resp = resp.on_hover_text(&it.full_path);
            let p_cm = it.full_path.clone();
            let dev_mode = app.p4_dev_mode;
            let pending_cls: Vec<String> = app
                .p4_snapshot
                .as_ref()
                .map(|s| {
                    s.changes
                        .iter()
                        .filter(|c| c.status == "pending")
                        .map(|c| c.number.clone())
                        .collect()
                })
                .unwrap_or_default();
            resp.context_menu(|ui| {
                ui.menu_button("Diff in External Editor", |ui| {
                    for ed in crate::editors::detected_editors().iter().filter(|e| e.supports_diff) {
                        if ui.button(format!("Diff in {}", ed.name)).clicked() {
                            app.open_p4_external_diff(p_cm.clone(), ed.clone());
                            ui.close_menu();
                        }
                    }
                });
                ui.separator();
                if dev_mode {
                    if ui.button("Checkout (p4 edit)").clicked() {
                        let p = p_cm.clone();
                        app.run_p4_write(format!("p4 edit {p}"), move |cfg, dev| {
                            crate::vcs_p4::p4_edit(&cfg, dev, &p)
                        });
                        ui.close_menu();
                    }
                    if ui.button("Mark for Delete (p4 delete)").clicked() {
                        let p = p_cm.clone();
                        app.run_p4_write(format!("p4 delete {p}"), move |cfg, dev| {
                            crate::vcs_p4::p4_delete(&cfg, dev, &p)
                        });
                        ui.close_menu();
                    }
                    if ui.button("Revert...").clicked() {
                        app.p4_confirm = Some(P4ConfirmAction::Revert {
                            path: p_cm.clone(),
                            unchanged_only: false,
                        });
                        ui.close_menu();
                    }
                    ui.menu_button("Move to CL...", |ui| {
                        if ui.button("default").clicked() {
                            let p = p_cm.clone();
                            app.run_p4_write(format!("p4 reopen -c default {p}"), move |cfg, dev| {
                                crate::vcs_p4::p4_reopen(&cfg, dev, "default", &p)
                            });
                            ui.close_menu();
                        }
                        for cl in &pending_cls {
                            if ui.button(format!("CL #{cl}")).clicked() {
                                let p = p_cm.clone();
                                let c = cl.clone();
                                app.run_p4_write(format!("p4 reopen -c {c} {p}"), move |cfg, dev| {
                                    crate::vcs_p4::p4_reopen(&cfg, dev, &c, &p)
                                });
                                ui.close_menu();
                            }
                        }
                    });
                    ui.separator();
                }
                crate::editors::show_file_context_menu(ui, None, Some(Path::new(&p_cm)), &p_cm, None);
            });
            if cb_resp.clicked() {
                toggled_review = Some(it.full_path.clone());
            } else if resp.clicked() {
                clicked = Some(it.full_path.clone());
            }
        }
    });

    if let Some(r) = toggled_review {
        app.toggle_p4_file_checked(r);
    }
    if let Some(p) = clicked {
        app.load_p4_diff(p);
    }
}

