use super::*;

pub(super) fn render_gh_tree_pane(app: &mut VersioningApp, parent_ui: &mut egui::Ui, rect: egui::Rect) {
    let mut child = parent_ui.new_child(egui::UiBuilder::new().max_rect(rect));
    child.set_clip_rect(rect);
    let ui = &mut child;
    let inner_w = rect.width();

    let (mod_plus_bin, only_right, only_left, changed_total) = if app.target_counts.3 > 0 || app.compare_stats.is_some() {
        app.target_counts
    } else {
        let p = &app.compare_progress;
        let m = p.modified.load(Ordering::Relaxed) + p.binary_diff.load(Ordering::Relaxed);
        let r = p.only_right.load(Ordering::Relaxed);
        let l = p.only_left.load(Ordering::Relaxed);
        (m, r, l, m + r + l)
    };

    // Compact 2-row header: Search + View Toggle, then clear M / + / - / Δ pills
    egui::Frame::new()
        .fill(theme::PANEL)
        .stroke(egui::Stroke::new(1.0_f32, theme::BORDER))
        .inner_margin(egui::Margin::symmetric(8, 6))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            // Row 1: Search + Flat/Tree toggle (+ Expand/Collapse when in Tree mode)
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let (srect, _) = ui.allocate_exact_size(Vec2::splat(13.0), egui::Sense::hover());
                icons::paint(ui.painter(), srect, Icon::Search, theme::MUTED);
                let right_btns = if app.flat_view { 80.0 } else { 130.0 };
                let sw = (ui.available_width() - right_btns).max(60.0);
                if ui
                    .add_sized(
                        Vec2::new(sw, 22.0),
                        egui::TextEdit::singleline(&mut app.compare_search).hint_text("Filter..."),
                    )
                    .changed()
                {
                    app.tree_dirty = true;
                }
                if icons::button(ui, Icon::Storage, Vec2::splat(22.0), app.compare_show_storage, false, "Disk Size / Folder Review").clicked() {
                    app.compare_show_storage = !app.compare_show_storage;
                    if app.compare_show_storage && app.compare_storage_stats.is_empty() && !app.compare_storage_busy {
                        app.refresh_compare_storage();
                    }
                }
                if icons::button(ui, Icon::All, Vec2::splat(22.0), !app.compare_show_storage && app.flat_view, false, "Mode Langsung (Flat list)").clicked() {
                    app.compare_show_storage = false;
                    if !app.flat_view {
                        app.flat_view = true;
                        app.tree_dirty = true;
                    }
                }
                if icons::button(ui, Icon::Folder, Vec2::splat(22.0), !app.compare_show_storage && !app.flat_view, false, "Mode Folder (Tree)").clicked() {
                    app.compare_show_storage = false;
                    if app.flat_view {
                        app.flat_view = false;
                        app.tree_dirty = true;
                    }
                }
                if !app.flat_view {
                    if icons::button(ui, Icon::ExpandAll, Vec2::splat(22.0), false, false, "Expand all")
                        .clicked()
                    {
                        app.expand_all_folders();
                    }
                    if icons::button(ui, Icon::CollapseAll, Vec2::splat(22.0), false, false, "Collapse all")
                        .clicked()
                    {
                        app.collapse_all_folders();
                    }
                }
            });
            ui.add_space(5.0);
            // Row 2: Prominent Modified / Added (+) / Removed (-) / All filter pills + scan toggles
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(3.0, 3.0);
                for (f, label, col, tip) in [
                    (
                        CompareFilter::Modified,
                        format!("M {mod_plus_bin}"),
                        theme::MODIFIED,
                        "Modified (M + Binary)",
                    ),
                    (
                        CompareFilter::OnlyRight,
                        format!("+{only_right}"),
                        theme::ADDED,
                        "Added in B (Bertambah)",
                    ),
                    (
                        CompareFilter::OnlyLeft,
                        format!("-{only_left}"),
                        theme::ERROR,
                        "Removed / Only in A (Berkurang)",
                    ),
                    (
                        CompareFilter::Changed,
                        format!("All {changed_total}"),
                        theme::ACCENT,
                        "All changed",
                    ),
                ] {
                    let active = app.compare_filter == f;
                    let fill = if active {
                        Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 44)
                    } else {
                        theme::SIDEBAR
                    };
                    let stroke = egui::Stroke::new(1.0_f32, if active { col } else { theme::BORDER });
                    let btn = egui::Button::new(
                        RichText::new(label)
                            .monospace()
                            .size(10.5)
                            .color(if active { col } else { theme::MUTED }),
                    )
                    .fill(fill)
                    .stroke(stroke)
                    .corner_radius(egui::CornerRadius::same(4))
                    .min_size(Vec2::new(0.0, 22.0));
                    if ui.add(btn).on_hover_text(tip).clicked() && app.compare_filter != f {
                        app.compare_filter = f;
                        app.active_scope.clear();
                        app.active_sub_scope.clear();
                        app.tree_dirty = true;
                    }
                }
                ui.separator();
                if icons::button(ui, Icon::Eol, Vec2::splat(22.0), app.ignore_eol, false, "Ignore CRLF/LF")
                    .clicked()
                {
                    app.ignore_eol = !app.ignore_eol;
                }
                if icons::button(ui, Icon::Code, Vec2::splat(22.0), app.code_only, false, "Code only")
                    .clicked()
                {
                    app.code_only = !app.code_only;
                    app.tree_dirty = true;
                }
                if icons::button(ui, Icon::Ignore, Vec2::splat(22.0), app.ignore_noise, false, "Ignore .p4ignore & build dirs")
                    .clicked()
                {
                    app.ignore_noise = !app.ignore_noise;
                }
                if icons::button(ui, Icon::Hash, Vec2::splat(22.0), app.verify_hash, false, "Verify XXH3 content hash")
                    .clicked()
                {
                    app.verify_hash = !app.verify_hash;
                }
                if icons::button(ui, Icon::Size, Vec2::splat(22.0), app.show_file_sizes, false, "Show file sizes (KB/MB)")
                    .clicked()
                {
                    app.show_file_sizes = !app.show_file_sizes;
                    app.save_config();
                }
                if icons::button(ui, Icon::SortSize, Vec2::splat(22.0), app.sort_by_size, false, "Sort largest files first")
                    .clicked()
                {
                    app.sort_by_size = !app.sort_by_size;
                    app.tree_dirty = true;
                }
                ui.separator();
                for (target, icon, tip) in [
                    (crate::app::ScopeTarget::Project, Icon::Project, "Project (*.uproject)"),
                    (crate::app::ScopeTarget::Engine, Icon::Engine, "Engine/"),
                    (crate::app::ScopeTarget::All, Icon::All, "All (Project + Engine)"),
                ] {
                    let act = app.compare_target == target;
                    if icons::button(ui, icon, Vec2::splat(22.0), act, false, tip).clicked() {
                        app.compare_target = target;
                        app.game_only = target == crate::app::ScopeTarget::Project;
                        app.active_scope.clear();
                        app.active_sub_scope.clear();
                        app.tree_dirty = true;
                    }
                }
            });
        });

    // Single-row Scope Pills strip (NO nested ScrollArea!)
    if app.scope_pills.len() > 1 {
        let mut pick_scope: Option<String> = None;
        let active_s = app.active_scope.clone();
        egui::Frame::new()
            .fill(theme::SIDEBAR)
            .inner_margin(egui::Margin::symmetric(8, 4))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(4.0, 3.0);
                    let total_shown: usize = app.scope_pills.iter().map(|(_, c)| *c).sum();
                    let all_active = active_s.is_empty();
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new(format!("All ({total_shown})"))
                                    .size(10.5)
                                    .color(if all_active { theme::ACCENT } else { theme::MUTED }),
                            )
                            .fill(if all_active { theme::MODIFIED_BG } else { theme::PANEL })
                            .stroke(egui::Stroke::new(
                                1.0_f32,
                                if all_active { theme::ACCENT } else { theme::BORDER },
                            ))
                            .corner_radius(egui::CornerRadius::same(10)),
                        )
                        .clicked()
                    {
                        pick_scope = Some(String::new());
                    }
                    for (name, cnt) in app.scope_pills.iter().take(8) {
                        let is_act = active_s == *name;
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new(format!("{name} ({cnt})"))
                                        .size(10.5)
                                        .color(if is_act { theme::ACCENT } else { theme::TEXT }),
                                )
                                .fill(if is_act { theme::MODIFIED_BG } else { theme::PANEL })
                                .stroke(egui::Stroke::new(
                                    1.0_f32,
                                    if is_act { theme::ACCENT } else { theme::BORDER },
                                ))
                                .corner_radius(egui::CornerRadius::same(10)),
                            )
                            .clicked()
                        {
                            pick_scope = Some(if is_act {
                                String::new()
                            } else {
                                name.clone()
                            });
                        }
                    }
                });
            });
        if let Some(s) = pick_scope {
            app.active_scope = s;
            app.active_sub_scope.clear();
            app.tree_dirty = true;
        }
    }

    // Sub-scope pills when a top scope (e.g. Engine) is selected
    if !app.active_scope.is_empty() && app.sub_scope_pills.len() > 1 {
        let mut pick_sub: Option<String> = None;
        let active_sub = app.active_sub_scope.clone();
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
                    for (name, cnt) in app.sub_scope_pills.iter().take(8) {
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
            app.active_sub_scope = s;
            app.tree_dirty = true;
        }
    }
    ui.separator();



    let body_top = ui.cursor().top();
    let footer_h = 24.0;
    let list_rect = egui::Rect::from_min_max(
        egui::Pos2::new(rect.min.x, body_top),
        egui::Pos2::new(rect.max.x, (rect.max.y - footer_h).max(body_top + 40.0)),
    );
    let footer_rect = egui::Rect::from_min_max(
        egui::Pos2::new(rect.min.x, list_rect.max.y),
        rect.max,
    );
    let mut bui = ui.new_child(egui::UiBuilder::new().max_rect(list_rect));
    bui.set_clip_rect(list_rect);

    if app.compare_show_storage {
        render_compare_sbs_folders(app, &mut bui, list_rect);
    } else if app.flat_view {
        render_flat_file_list(app, &mut bui);
    } else {
        render_tree_file_list(app, &mut bui, inner_w);
    }

    // Crisp bottom review progress footer bar
    let mut fui = ui.new_child(egui::UiBuilder::new().max_rect(footer_rect));
    fui.set_clip_rect(footer_rect);
    fui.painter().rect_filled(footer_rect, egui::CornerRadius::ZERO, theme::PANEL);
    fui.painter().line_segment(
        [footer_rect.left_top(), footer_rect.right_top()],
        egui::Stroke::new(1.0_f32, theme::BORDER),
    );
    let total_visible = if app.flat_view {
        app.flat_file_rows.len()
    } else {
        app.flat_tree_rows.iter().filter(|r| !r.is_folder).count()
    };
    let rev_cnt = app.reviewed_files.len();
    let inner_fr = footer_rect.shrink2(Vec2::new(8.0, 2.0));
    let mut fri = fui.new_child(egui::UiBuilder::new().max_rect(inner_fr));
        fri.horizontal_centered(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                if icons::button(ui, Icon::EyeOff, Vec2::splat(18.0), app.hide_reviewed, false, "Hide reviewed").clicked() {
                    app.hide_reviewed = !app.hide_reviewed;
                    app.tree_dirty = true;
                }
                if total_visible > 0
                    && icons::button(ui, Icon::Copy, Vec2::splat(18.0), false, false, "Copy changed file list (Markdown)").clicked()
                {
                    let mut lines = Vec::new();
                    if app.flat_view {
                        for e in &app.flat_file_rows {
                            let tag = match e.status {
                                CompareStatus::Modified => "M",
                                CompareStatus::OnlyLeft => "-",
                                CompareStatus::OnlyRight => "+",
                                CompareStatus::BinaryDiff => "*",
                                CompareStatus::Identical => "=",
                            };
                            lines.push(format!("- [{tag}] {}", e.rel_path));
                        }
                    } else {
                        for r in &app.flat_tree_rows {
                            if r.is_folder {
                                continue;
                            }
                            let tag = match r.status {
                                CompareStatus::Modified => "M",
                                CompareStatus::OnlyLeft => "-",
                                CompareStatus::OnlyRight => "+",
                                CompareStatus::BinaryDiff => "*",
                                CompareStatus::Identical => "=",
                            };
                            lines.push(format!("- [{tag}] {}", r.full_path));
                        }
                    }
                    let count = lines.len();
                    ui.ctx().copy_text(lines.join("\n"));
                    app.status_banner = format!("Copied {count} files to clipboard");
                }
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    let footer_txt = if app.show_file_sizes && app.flat_view {
                        let vis_bytes: u64 = app
                            .flat_file_rows
                            .iter()
                            .filter_map(|e| e.right_size.or(e.left_size))
                            .sum();
                        format!("{total_visible} • {rev_cnt} • {}", format_bytes(vis_bytes))
                    } else {
                        format!("{total_visible} • {rev_cnt}")
                    };
                    ui.label(
                        RichText::new(footer_txt)
                            .monospace()
                            .size(10.0)
                            .color(if rev_cnt > 0 { theme::ADDED } else { theme::MUTED }),
                    );
                });
            });
        });
}

pub(super) fn render_flat_file_list(app: &mut VersioningApp, bui: &mut egui::Ui) {
    if app.flat_file_rows.is_empty() {
        bui.centered_and_justified(|ui| {
            let (r, _) = ui.allocate_exact_size(Vec2::splat(32.0), egui::Sense::hover());
            icons::paint(ui.painter(), r, Icon::Compare, theme::BORDER);
        });
        return;
    }

    let row_h = 36.0;
    let selected = app.selected_compare_file.as_deref();
    let mut clicked_file: Option<String> = None;
    let mut toggled_review: Option<String> = None;
    let count = app.flat_file_rows.len();

    bui.spacing_mut().item_spacing.y = 0.0;
    let mut sa = ScrollArea::vertical()
        .id_salt("gh_flat_files")
        .auto_shrink([false, false]);
    if app.scroll_to_selected {
        if let Some(sel) = app.selected_compare_file.as_deref() {
            if let Some(sel_idx) = app.flat_file_rows.iter().position(|e| e.rel_path == sel) {
                let target_y = (sel_idx as f32 * row_h - bui.available_height() * 0.45).max(0.0);
                sa = sa.vertical_scroll_offset(target_y);
            }
        }
        app.scroll_to_selected = false;
    }
    sa.show_rows(bui, row_h, count, |ui, range| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for idx in range {
                let entry = &app.flat_file_rows[idx];
                let row_w = ui.available_width();
                let (rrect, resp) =
                    ui.allocate_exact_size(Vec2::new(row_w, row_h), egui::Sense::click());
                let is_sel = selected == Some(entry.rel_path.as_str());
                let is_rev = app.reviewed_files.contains(&entry.rel_path);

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
                if bg != Color32::TRANSPARENT {
                    ui.painter().rect_filled(rrect, egui::CornerRadius::ZERO, bg);
                }
                if is_sel {
                    ui.painter().rect_filled(
                        egui::Rect::from_min_size(rrect.min, Vec2::new(3.5, rrect.height())),
                        egui::CornerRadius::ZERO,
                        theme::ACCENT,
                    );
                    let border_col = Color32::from_rgba_unmultiplied(172, 209, 255, 145);
                    ui.painter().line_segment([rrect.left_top(), rrect.right_top()], egui::Stroke::new(1.0_f32, border_col));
                    ui.painter().line_segment([egui::Pos2::new(rrect.left(), rrect.bottom() - 0.5), egui::Pos2::new(rrect.right(), rrect.bottom() - 0.5)], egui::Stroke::new(1.0_f32, border_col));
                } else if is_hov {
                    ui.painter().rect_filled(
                        egui::Rect::from_min_size(rrect.min, Vec2::new(2.0, rrect.height())),
                        egui::CornerRadius::ZERO,
                        Color32::from_rgba_unmultiplied(172, 209, 255, 110),
                    );
                }
                ui.painter().line_segment(
                    [
                        egui::Pos2::new(rrect.left(), rrect.bottom() - 0.5),
                        egui::Pos2::new(rrect.right(), rrect.bottom() - 0.5),
                    ],
                    egui::Stroke::new(0.5_f32, theme::BORDER),
                );

                // Reviewed checkbox
                let cb_rect = egui::Rect::from_center_size(
                    egui::Pos2::new(rrect.left() + 14.0, rrect.center().y),
                    Vec2::splat(14.0),
                );
                let cb_resp = ui.interact(
                    cb_rect.expand(4.0),
                    ui.id().with(("rev_cb", idx)),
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
                    egui::Stroke::new(
                        1.0_f32,
                        if is_rev { theme::ADDED } else { theme::MUTED },
                    ),
                    egui::StrokeKind::Inside,
                );
                if is_rev {
                    icons::paint_check(ui.painter(), cb_rect.shrink(1.5), theme::ADDED);
                }

                // Status badge
                let (bcol, btxt) = match entry.status {
                    CompareStatus::Modified => (theme::MODIFIED, "M"),
                    CompareStatus::OnlyLeft => (theme::ERROR, "-"),
                    CompareStatus::OnlyRight => (theme::ADDED, "+"),
                    CompareStatus::BinaryDiff => (theme::WARN, "*"),
                    CompareStatus::Identical => (theme::MUTED, "="),
                };
                let badge_rect = egui::Rect::from_center_size(
                    egui::Pos2::new(rrect.left() + 34.0, rrect.center().y),
                    Vec2::splat(16.0),
                );
                ui.painter().rect_filled(
                    badge_rect,
                    egui::CornerRadius::same(3),
                    Color32::from_rgba_unmultiplied(bcol.r(), bcol.g(), bcol.b(), 36),
                );
                ui.painter().text(
                    badge_rect.center(),
                    egui::Align2::CENTER_CENTER,
                    btxt,
                    egui::FontId::monospace(10.5),
                    bcol,
                );

                // Filename (line 1) + parent folder (line 2)
                let (dir, name) = match entry.rel_path.rsplit_once('/') {
                    Some((d, n)) => (d, n),
                    None => ("(root)", entry.rel_path.as_str()),
                };
                let right_pad = if app.show_file_sizes { 74.0 } else { 8.0 };
                let text_rect = egui::Rect::from_min_max(
                    egui::Pos2::new(rrect.left() + 48.0, rrect.top()),
                    egui::Pos2::new((rrect.right() - right_pad).max(rrect.left() + 60.0), rrect.bottom()),
                );
                let cp = ui.painter().with_clip_rect(text_rect);
                cp.text(
                    egui::Pos2::new(text_rect.left(), text_rect.top() + 10.0),
                    egui::Align2::LEFT_CENTER,
                    name,
                    egui::FontId::proportional(12.0),
                    if is_sel { Color32::WHITE } else if is_rev { theme::MUTED } else { theme::TEXT },
                );
                cp.text(
                    egui::Pos2::new(text_rect.left(), text_rect.top() + 25.0),
                    egui::Align2::LEFT_CENTER,
                    dir,
                    egui::FontId::monospace(10.0),
                    theme::MUTED,
                );
                if app.show_file_sizes {
                    if let Some(sz) = entry.right_size.or(entry.left_size) {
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
                            format_bytes(sz),
                            egui::FontId::monospace(10.0),
                            scol,
                        );
                    }
                    if let (Some(ls), Some(rs)) = (entry.left_size, entry.right_size) {
                        if ls != rs {
                            let (sign, mag, dcol) = if rs > ls {
                                ("+", rs - ls, theme::ADDED)
                            } else {
                                ("-", ls - rs, theme::ERROR)
                            };
                            ui.painter().text(
                                egui::Pos2::new(rrect.right() - 8.0, rrect.top() + 25.0),
                                egui::Align2::RIGHT_CENTER,
                                format!("{sign}{}", format_bytes(mag)),
                                egui::FontId::monospace(9.5),
                                dcol,
                            );
                        }
                    }
                }

                let lp = Path::new(app.left_path.trim()).join(&entry.rel_path);
                let rp = Path::new(app.right_path.trim()).join(&entry.rel_path);
                let rel_cm = entry.rel_path.clone();
                let resp = resp.on_hover_text(&entry.rel_path);
                resp.context_menu(|ui| {
                    crate::editors::show_file_context_menu(ui, Some(&lp), Some(&rp), &rel_cm, None);
                });
                if cb_resp.clicked() {
                    toggled_review = Some(entry.rel_path.clone());
                } else if resp.clicked() {
                    clicked_file = Some(entry.rel_path.clone());
                }
            }
        });

    if let Some(p) = toggled_review {
        if !app.reviewed_files.remove(&p) {
            app.reviewed_files.insert(p);
        }
    }
    if let Some(p) = clicked_file {
        app.load_compare_diff(p);
    }
}

pub(super) fn render_tree_file_list(app: &mut VersioningApp, bui: &mut egui::Ui, inner_w: f32) {
    if app.flat_tree_rows.is_empty() {
        bui.centered_and_justified(|ui| {
            let (r, _) = ui.allocate_exact_size(Vec2::splat(32.0), egui::Sense::hover());
            icons::paint(ui.painter(), r, Icon::Compare, theme::BORDER);
        });
        return;
    }

    let mut toggle_folder: Option<String> = None;
    let mut clicked_file: Option<String> = None;
    let selected = app.selected_compare_file.as_deref();
    let row_count = app.flat_tree_rows.len();

    bui.spacing_mut().item_spacing.y = 0.0;
    ScrollArea::vertical()
        .id_salt("gh_compare_tree")
        .auto_shrink([false, false])
        .show_rows(bui, TREE_ROW_H, row_count, |ui, row_range| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for idx in row_range {
                let row = &app.flat_tree_rows[idx];
                let row_w = ui.available_width();
                let (rrect, resp) =
                    ui.allocate_exact_size(Vec2::new(row_w, TREE_ROW_H), egui::Sense::click());
                let is_sel = !row.is_folder && selected == Some(row.full_path.as_str());

                if resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                let bg = if is_sel {
                    Color32::from_rgb(0x18, 0x24, 0x33)
                } else if resp.hovered() {
                    Color32::from_rgb(0x18, 0x1E, 0x26)
                } else {
                    Color32::TRANSPARENT
                };
                if bg != Color32::TRANSPARENT {
                    ui.painter().rect_filled(rrect, egui::CornerRadius::ZERO, bg);
                }
                if is_sel {
                    ui.painter().rect_filled(
                        egui::Rect::from_min_size(rrect.min, Vec2::new(2.5, rrect.height())),
                        egui::CornerRadius::ZERO,
                        theme::ACCENT,
                    );
                }

                for d in 0..row.depth {
                    let gx = rrect.left() + 10.0 + (d as f32) * 12.0;
                    if gx < rrect.right() - 20.0 {
                        ui.painter().line_segment(
                            [egui::Pos2::new(gx, rrect.top()), egui::Pos2::new(gx, rrect.bottom())],
                            egui::Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(172, 209, 255, 22)),
                        );
                    }
                }
                let indent = ((row.depth as f32) * 12.0).min(inner_w * 0.38);
                let ir = egui::Rect::from_min_max(
                    egui::Pos2::new(rrect.left() + 8.0 + indent, rrect.top()),
                    egui::Pos2::new(rrect.right() - 8.0, rrect.bottom()),
                );
                let mut rui = ui.new_child(egui::UiBuilder::new().max_rect(ir));
                rui.set_clip_rect(ir);
                rui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = 5.0;
                    if row.is_folder {
                        let (crect, _) = ui.allocate_exact_size(Vec2::splat(11.0), egui::Sense::hover());
                        icons::paint_chevron(ui.painter(), crect, row.is_expanded, theme::MUTED);
                        let (irect, _) =
                            ui.allocate_exact_size(Vec2::splat(13.0), egui::Sense::hover());
                        icons::paint(
                            ui.painter(),
                            irect,
                            if row.is_expanded {
                                Icon::FolderOpen
                            } else {
                                Icon::Folder
                            },
                            theme::ACCENT,
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            if row.count_left > 0 {
                                ui.label(RichText::new(format!("-{}", row.count_left)).monospace().size(10.0).color(theme::ERROR));
                            }
                            if row.count_right > 0 {
                                ui.label(RichText::new(format!("+{}", row.count_right)).monospace().size(10.0).color(theme::ADDED));
                            }
                            if row.count_mod > 0 {
                                ui.label(RichText::new(format!("M{}", row.count_mod)).monospace().size(10.0).color(theme::MODIFIED));
                            }
                            if row.count_bin > 0 {
                                ui.label(RichText::new(format!("*{}", row.count_bin)).monospace().size(10.0).color(theme::WARN));
                            }
                            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                ui.add(
                                    egui::Label::new(RichText::new(&row.name).strong().size(12.0).color(theme::TEXT))
                                        .truncate(),
                                );
                            });
                        });
                    } else {
                        let (col, tag) = match row.status {
                            CompareStatus::Modified => (theme::MODIFIED, "M"),
                            CompareStatus::OnlyLeft => (theme::ERROR, "-"),
                            CompareStatus::OnlyRight => (theme::ADDED, "+"),
                            CompareStatus::BinaryDiff => (theme::WARN, "*"),
                            CompareStatus::Identical => (theme::MUTED, "="),
                        };
                        ui.label(RichText::new(tag).monospace().strong().size(11.0).color(col));
                        if app.show_file_sizes {
                            if let Some(sz) = row.right_size.or(row.left_size) {
                                let scol = if sz >= 100 * 1024 * 1024 {
                                    theme::ERROR
                                } else if sz >= 10 * 1024 * 1024 {
                                    theme::WARN
                                } else {
                                    theme::MUTED
                                };
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    ui.label(RichText::new(format_bytes(sz)).monospace().size(10.0).color(scol));
                                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                        ui.add(
                                            egui::Label::new(RichText::new(&row.name).size(12.0).color(col))
                                                .truncate(),
                                        );
                                    });
                                });
                            } else {
                                ui.add(
                                    egui::Label::new(RichText::new(&row.name).size(12.0).color(col))
                                        .truncate(),
                                );
                            }
                        } else {
                            ui.add(
                                egui::Label::new(RichText::new(&row.name).size(12.0).color(col))
                                    .truncate(),
                            );
                        }
                    }
                });

                let resp = resp.on_hover_text(&row.full_path);
                if !row.is_folder {
                    let lp = Path::new(app.left_path.trim()).join(&row.full_path);
                    let rp = Path::new(app.right_path.trim()).join(&row.full_path);
                    let rel_cm = row.full_path.clone();
                    resp.context_menu(|ui| {
                        crate::editors::show_file_context_menu(ui, Some(&lp), Some(&rp), &rel_cm, None);
                    });
                }
                if resp.clicked() {
                    if row.is_folder {
                        toggle_folder = Some(row.full_path.clone());
                    } else {
                        clicked_file = Some(row.full_path.clone());
                    }
                }
            }
        });

    if let Some(dir) = toggle_folder {
        if !app.collapsed_folders.remove(&dir) {
            app.collapsed_folders.insert(dir);
        }
        app.tree_dirty = true;
    }
    if let Some(path) = clicked_file {
        app.load_compare_diff(path);
    }
}

