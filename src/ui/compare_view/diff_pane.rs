use super::*;

pub(super) fn render_gh_diff_pane(app: &mut VersioningApp, parent_ui: &mut egui::Ui, rect: egui::Rect) {
    let mut child = parent_ui.new_child(egui::UiBuilder::new().max_rect(rect));
    child.set_clip_rect(rect);
    let ui = &mut child;
    let inner_w = rect.width();

    if app.diff_busy {
        ui.centered_and_justified(|ui| {
            ui.add(egui::Spinner::new().color(theme::ACCENT));
        });
        return;
    }

    let Some(ref diff) = app.selected_file_diff else {
        if app.compare_entries.is_empty() {
            ui.centered_and_justified(|ui| {
                let (r, _) = ui.allocate_exact_size(Vec2::splat(36.0), egui::Sense::hover());
                icons::paint(ui.painter(), r, Icon::SideBySide, theme::BORDER);
            });
        } else {
            let (m, l, r, b) = if let Some(ref s) = app.compare_stats {
                (s.modified, s.only_left, s.only_right, s.binary_diff)
            } else {
                let p = &app.compare_progress;
                (
                    p.modified.load(Ordering::Relaxed),
                    p.only_left.load(Ordering::Relaxed),
                    p.only_right.load(Ordering::Relaxed),
                    p.binary_diff.load(Ordering::Relaxed),
                )
            };
            let mut jump_scope: Option<String> = None;
            ui.centered_and_justified(|ui| {
                egui::Frame::new()
                    .fill(theme::PANEL)
                    .stroke(egui::Stroke::new(1.0_f32, theme::BORDER))
                    .corner_radius(egui::CornerRadius::same(8))
                    .inner_margin(egui::Margin::symmetric(20, 16))
                    .show(ui, |ui| {
                        ui.set_max_width(420.0);
                        ui.vertical_centered(|ui| {
                            ui.label(RichText::new("Summary").strong().size(14.0).color(theme::TEXT));
                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 10.0;
                                ui.label(RichText::new(format!("M {m}")).monospace().strong().size(12.0).color(theme::MODIFIED));
                                ui.label(RichText::new(format!("+{r}")).monospace().strong().size(12.0).color(theme::ADDED));
                                ui.label(RichText::new(format!("-{l}")).monospace().strong().size(12.0).color(theme::ERROR));
                                ui.label(RichText::new(format!("*{b}")).monospace().strong().size(12.0).color(theme::WARN));
                            });
                            if !app.scope_pills.is_empty() {
                                ui.add_space(10.0);
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
                                    for (name, cnt) in app.scope_pills.iter().take(6) {
                                        if ui
                                            .add(
                                                egui::Button::new(RichText::new(format!("{name} ({cnt})")).size(11.0).color(theme::ACCENT))
                                                    .fill(theme::MODIFIED_BG)
                                                    .stroke(egui::Stroke::new(1.0_f32, theme::ACCENT))
                                                    .corner_radius(egui::CornerRadius::same(10)),
                                            )
                                            .clicked()
                                        {
                                            jump_scope = Some(name.clone());
                                        }
                                    }
                                });
                            }
                            ui.add_space(12.0);
                            ui.label(
                                RichText::new("↑ / ↓  Step files   •   Right-click  Open in VS Code / AG / VS 2022   •   ✓  Reviewed")
                                    .size(10.5)
                                    .color(theme::MUTED),
                            );
                        });
                    });
            });
            if let Some(s) = jump_scope {
                app.active_scope = s;
                app.active_sub_scope.clear();
                app.tree_dirty = true;
            }
        }
        return;
    };

    let rel_path = diff.rel_path.clone();
    let unified = diff.unified.clone();
    let is_binary = diff.is_binary;
    let added_lines = diff.added_lines;
    let removed_lines = diff.removed_lines;
    let is_rev = app.reviewed_files.contains(&rel_path);
    let nav_info = if app.flat_view && !app.flat_file_rows.is_empty() {
        let pos = app
            .flat_file_rows
            .iter()
            .position(|e| e.rel_path == rel_path)
            .map(|i| i + 1)
            .unwrap_or(0);
        Some((pos, app.flat_file_rows.len()))
    } else {
        None
    };

    let mut toggle_rev = false;
    let mut step_delta: isize = 0;
    let mut hunk_delta: isize = 0;
    let hunk_count = if app.diff_mode == DiffMode::SideBySide && !is_binary {
        let active_rows = if app.diff_hunks_only && !diff.hunk_rows.is_empty() {
            &diff.hunk_rows
        } else {
            &diff.full_rows
        };
        active_rows
            .iter()
            .filter(|r| r.left_kind == DiffLineKind::HunkHeader)
            .count()
    } else {
        0
    };
    if hunk_count > 0 && !ui.ctx().wants_keyboard_input() {
        if crate::app::shortcut_pressed(ui.ctx(), &app.keybindings.next_hunk) {
            hunk_delta = 1;
        } else if crate::app::shortcut_pressed(ui.ctx(), &app.keybindings.prev_hunk) {
            hunk_delta = -1;
        }
    }

    let hdr_w = (rect.width() - 24.0).max(160.0);
    egui::Frame::new()
        .fill(theme::PANEL)
        .stroke(egui::Stroke::new(1.0_f32, theme::BORDER))
        .inner_margin(egui::Margin::symmetric(10, 5))
        .show(ui, |ui| {
            ui.set_width(hdr_w);
            ui.set_max_width(hdr_w);
            // Row 1: File path + delta + Review check + prev/next nav
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    if let Some((pos, total)) = nav_info {
                        if icons::button(ui, Icon::Next, Vec2::splat(20.0), false, false, "Next file (Down arrow)").clicked() {
                            step_delta = 1;
                        }
                        if icons::button(ui, Icon::Prev, Vec2::splat(20.0), false, false, "Prev file (Up arrow)").clicked() {
                            step_delta = -1;
                        }
                        ui.label(
                            RichText::new(format!("{pos}/{total}"))
                                .monospace()
                                .size(10.0)
                                .color(theme::MUTED),
                        );
                    }
                    if icons::button(ui, Icon::Check, Vec2::splat(20.0), is_rev, false, if is_rev { "Reviewed" } else { "Mark reviewed" }).clicked() {
                        toggle_rev = true;
                    }
                    if !is_binary {
                        ui.label(RichText::new(format!("-{removed_lines}")).monospace().size(10.5).color(theme::ERROR));
                        ui.label(RichText::new(format!("+{added_lines}")).monospace().size(10.5).color(theme::ADDED));
                    }
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.add(
                            egui::Label::new(
                                RichText::new(&rel_path)
                                    .monospace()
                                    .strong()
                                    .size(11.5)
                                    .color(theme::TEXT),
                            )
                            .truncate(),
                        )
                        .on_hover_text(&rel_path)
                        .context_menu(|ui| {
                            let lp = Path::new(app.left_path.trim()).join(&rel_path);
                            let rp = Path::new(app.right_path.trim()).join(&rel_path);
                            crate::editors::show_file_context_menu(ui, Some(&lp), Some(&rp), &rel_path, None);
                        });
                    });
                });
            });
            ui.add_space(3.0);
            // Row 2: View modes + Hunk nav (left) | External editor + Copy diff (right)
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                if icons::button(ui, Icon::SideBySide, Vec2::splat(21.0), app.diff_mode == DiffMode::SideBySide && !app.compare_edit_mode, false, "Split").clicked() {
                    app.compare_edit_mode = false;
                    app.diff_mode = DiffMode::SideBySide;
                }
                if icons::button(ui, Icon::Unified, Vec2::splat(21.0), app.diff_mode == DiffMode::Unified, false, "Unified").clicked() {
                    app.compare_edit_mode = false;
                    app.diff_mode = DiffMode::Unified;
                }
                if !is_binary {
                    if icons::button(ui, Icon::Edit, Vec2::splat(21.0), app.compare_edit_mode, false, "Inline Code Editor (Ctrl+S to save)").clicked() {
                        app.compare_edit_mode = !app.compare_edit_mode;
                        if app.compare_edit_mode {
                            let target = Path::new(app.right_path.trim()).join(&rel_path);
                            app.open_inline_editor(target);
                        }
                    }
                    if app.diff_mode == DiffMode::SideBySide && !app.compare_edit_mode {
                        if icons::button(ui, Icon::Hunk, Vec2::splat(21.0), app.diff_hunks_only, false, "Hunks / Full").clicked() {
                            app.diff_hunks_only = !app.diff_hunks_only;
                        }
                    }
                }
                if hunk_count > 0 && !app.compare_edit_mode {
                    ui.separator();
                    let cur_h = (app.current_hunk_idx.min(hunk_count - 1)) + 1;
                    ui.label(
                        RichText::new(format!("H {cur_h}/{hunk_count}"))
                            .monospace()
                            .size(10.0)
                            .color(theme::ACCENT),
                    );
                    if icons::button(ui, Icon::Up, Vec2::splat(20.0), false, false, "Prev hunk (Alt+Up)").clicked() {
                        hunk_delta = -1;
                    }
                    if icons::button(ui, Icon::Down, Vec2::splat(20.0), false, false, "Next hunk (Alt+Down)").clicked() {
                        hunk_delta = 1;
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    if icons::button(ui, Icon::Copy, Vec2::splat(21.0), false, false, "Copy full diff")
                        .clicked()
                        && !unified.is_empty()
                    {
                        ui.ctx().copy_text(unified.clone());
                    }
                    let lp_hdr = Path::new(app.left_path.trim()).join(&rel_path);
                    let rp_hdr = Path::new(app.right_path.trim()).join(&rel_path);
                    crate::editors::primary_editor_button(ui, Some(&lp_hdr), Some(&rp_hdr));
                });
            });
        });

    if toggle_rev {
        if !app.reviewed_files.remove(&rel_path) {
            app.reviewed_files.insert(rel_path.clone());
        }
    }
    if step_delta != 0 {
        app.select_adjacent_file(step_delta);
        return;
    }

    let Some(ref diff) = app.selected_file_diff else {
        return;
    };

    if let Some(ref note) = diff.note {
        egui::Frame::new()
            .fill(theme::SIDEBAR)
            .inner_margin(egui::Margin::symmetric(12, 8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new(note).color(theme::MUTED).size(12.0));
                if let (Some(ls), Some(rs)) = (diff.left_size, diff.right_size) {
                    ui.label(
                        RichText::new(format!("A: {}  |  B: {}", format_bytes(ls), format_bytes(rs)))
                            .monospace()
                            .size(11.0)
                            .color(theme::TEXT),
                    );
                }
            });
    }

    if diff.is_binary {
        let lp = std::path::Path::new(app.left_path.trim()).join(&rel_path);
        let rp = std::path::Path::new(app.right_path.trim()).join(&rel_path);
        let ls = std::fs::metadata(&lp).ok().map(|m| m.len());
        let rs = std::fs::metadata(&rp).ok().map(|m| m.len());
        ui.add_space(16.0);
        crate::ui::workspace_shell::render_binary_asset_diff_card(
            ui,
            &rel_path,
            lp.is_file().then_some(lp.as_path()),
            rp.is_file().then_some(rp.as_path()),
            ls,
            rs,
        );
        return;
    }

    let body_top = ui.cursor().top();
    let body_rect = egui::Rect::from_min_max(egui::Pos2::new(rect.min.x, body_top), rect.max);
    let mut bui = ui.new_child(egui::UiBuilder::new().max_rect(body_rect));
    bui.set_clip_rect(body_rect);

    if app.compare_edit_mode {
        let mut do_save = false;
        let mut do_reload = false;
        if bui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::S)) {
            do_save = true;
        }
        egui::Frame::new()
            .fill(theme::SIDEBAR)
            .stroke(egui::Stroke::new(1.0_f32, theme::BORDER))
            .inner_margin(egui::Margin::symmetric(10, 4))
            .show(&mut bui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    if icons::button(ui, Icon::Check, Vec2::splat(22.0), false, true, "Save (Ctrl+S)").clicked() {
                        do_save = true;
                    }
                    if icons::button(ui, Icon::Refresh, Vec2::splat(22.0), false, false, "Reload from disk").clicked() {
                        do_reload = true;
                    }
                    if app.inline_edit_dirty {
                        theme::badge(ui, "Unsaved", theme::WARN, Color32::from_rgba_unmultiplied(251, 191, 36, 36));
                    }
                    if let Some(ref err) = app.inline_edit_error {
                        ui.label(RichText::new(err).size(10.5).color(theme::ERROR));
                    } else if let Some(ref p) = app.inline_edit_path {
                        ui.add(
                            egui::Label::new(RichText::new(p.to_string_lossy().to_string()).monospace().size(10.0).color(theme::MUTED))
                                .truncate(),
                        );
                    }
                });
            });
        ScrollArea::both()
            .id_salt("compare_inline_code_editor")
            .auto_shrink([false, false])
            .show(&mut bui, |ui| {
                let avail = ui.available_size().max(Vec2::new(200.0, 200.0));
                let resp = ui.add_sized(
                    avail,
                    egui::TextEdit::multiline(&mut app.inline_edit_buf)
                        .code_editor()
                        .lock_focus(true)
                        .font(egui::FontId::monospace(12.0)),
                );
                if resp.changed() {
                    app.inline_edit_dirty = true;
                }
            });
        if do_save {
            app.save_inline_editor(false);
        } else if do_reload {
            if let Some(p) = app.inline_edit_path.clone() {
                app.open_inline_editor(p);
            }
        }
        return;
    }

    match app.diff_mode {
        DiffMode::Unified => {
            let l_lbl = short_root_label(&app.left_path);
            let r_lbl = short_root_label(&app.right_path);
            let bar_w = (inner_w - 22.0).floor().max(240.0);
            let (bar, _) = bui.allocate_exact_size(Vec2::new(bar_w, 22.0), egui::Sense::hover());
            bui.painter().rect_filled(bar, egui::CornerRadius::ZERO, theme::SIDEBAR);
            bui.painter().line_segment(
                [
                    egui::Pos2::new(bar.left(), bar.bottom() - 0.5),
                    egui::Pos2::new(bar.right(), bar.bottom() - 0.5),
                ],
                egui::Stroke::new(1.0_f32, theme::BORDER),
            );
            let mut cui = bui.new_child(egui::UiBuilder::new().max_rect(bar.shrink2(Vec2::new(8.0, 2.0))));
            cui.set_clip_rect(bar);
            cui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                theme::badge(ui, "A", theme::ERROR, theme::ERROR_BG);
                ui.label(RichText::new(&l_lbl).strong().size(11.0).color(theme::TEXT));
                ui.label(RichText::new("->").size(10.5).color(theme::MUTED));
                theme::badge(ui, "B", theme::ADDED, theme::ADDED_BG);
                ui.label(RichText::new(&r_lbl).strong().size(11.0).color(theme::TEXT));
            });
            ScrollArea::both()
                .id_salt("gh_unified_diff")
                .auto_shrink([false, false])
                .show(&mut bui, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    for line in diff.unified.lines() {
                        let (fg, bg) = if line.starts_with("+++") || line.starts_with("---") {
                            (theme::MUTED, Color32::TRANSPARENT)
                        } else if line.starts_with("@@") {
                            (theme::ACCENT, theme::MODIFIED_BG)
                        } else if line.starts_with('+') {
                            (theme::ADDED, theme::ADDED_BG)
                        } else if line.starts_with('-') {
                            (theme::ERROR, theme::ERROR_BG)
                        } else {
                            (theme::TEXT, Color32::TRANSPARENT)
                        };
                        let (r, _) = ui.allocate_exact_size(
                            Vec2::new(inner_w.max(600.0), DIFF_ROW_H),
                            egui::Sense::hover(),
                        );
                        if bg != Color32::TRANSPARENT {
                            ui.painter().rect_filled(r, egui::CornerRadius::ZERO, bg);
                        }
                        ui.painter().text(
                            egui::Pos2::new(r.left() + 8.0, r.center().y),
                            egui::Align2::LEFT_CENTER,
                            line,
                            egui::FontId::monospace(12.0),
                            fg,
                        );
                    }
                });
        }
        DiffMode::SideBySide => {
            let rows: &[DiffRow] = if app.diff_hunks_only && !diff.hunk_rows.is_empty() {
                &diff.hunk_rows
            } else {
                &diff.full_rows
            };
            if rows.is_empty() {
                bui.label(RichText::new("=").color(theme::MUTED));
                return;
            }
            let total_w = (inner_w - 22.0).floor().max(240.0);
            let gap = 2.0;
            let col_w = ((total_w - gap) * 0.5).floor().max(120.0);
            let gutter_w = 34.0;
            let pad_x = 6.0;
            let text_w = (col_w - gutter_w - pad_x - 2.0).floor().max(60.0);
            let l_lbl = short_root_label(&app.left_path);
            let r_lbl = short_root_label(&app.right_path);
            let l_full = Path::new(app.left_path.trim()).join(&rel_path).to_string_lossy().to_string();
            let r_full = Path::new(app.right_path.trim()).join(&rel_path).to_string_lossy().to_string();
            paint_source_col_bar(
                &mut bui,
                total_w,
                col_w,
                gap,
                "A",
                theme::ERROR,
                theme::ERROR_BG,
                &l_lbl,
                app.left_path.trim(),
                &l_full,
                "B",
                theme::ADDED,
                theme::ADDED_BG,
                &r_lbl,
                app.right_path.trim(),
                &r_full,
            );
            let layout = get_or_compute_diff_layout(
                &bui,
                "gh_sbs_layout_cache",
                &rel_path,
                app.diff_hunks_only,
                rows,
                text_w,
            );
            let offsets = &layout.offsets;
            let acc_y = layout.total_h;

            let mut scroll_target_y = app.pending_diff_scroll_y.take();
            if hunk_delta != 0 && !layout.hunk_indices.is_empty() {
                let last = layout.hunk_indices.len().saturating_sub(1);
                let next_h = (app.current_hunk_idx as isize + hunk_delta).clamp(0, last as isize) as usize;
                app.current_hunk_idx = next_h;
                let row_idx = layout.hunk_indices[next_h];
                scroll_target_y = Some((offsets[row_idx] - 6.0).max(0.0));
            }

            let mut sa = ScrollArea::vertical()
                .id_salt("virt_sbs_diff")
                .auto_shrink([false, false]);
            if let Some(ty) = scroll_target_y {
                sa = sa.vertical_scroll_offset(ty);
            }
            sa.show_viewport(&mut bui, |ui, viewport| {
                    let (canvas, c_resp) = ui.allocate_exact_size(
                        Vec2::new(total_w, acc_y),
                        egui::Sense::click(),
                    );
                    let cm_line = c_resp.hover_pos().or_else(|| c_resp.interact_pointer_pos()).and_then(|pos| {
                        let rel_y = (pos.y - canvas.min.y).max(0.0);
                        let idx = offsets.partition_point(|&y| y <= rel_y).saturating_sub(1).min(rows.len().saturating_sub(1));
                        rows.get(idx).and_then(|r| r.right_no.or(r.left_no))
                    });
                    c_resp.context_menu(|ui| {
                        let lp = Path::new(app.left_path.trim()).join(&rel_path);
                        let rp = Path::new(app.right_path.trim()).join(&rel_path);
                        crate::editors::show_file_context_menu(ui, Some(&lp), Some(&rp), &rel_path, cm_line);
                    });
                    let vp_top = (viewport.min.y - 120.0).max(0.0);
                    let vp_bot = viewport.max.y + 120.0;
                    let first = offsets
                        .partition_point(|&y| y < vp_top)
                        .saturating_sub(1);

                    for idx in first..rows.len() {
                        let y0 = offsets[idx];
                        if y0 > vp_bot {
                            break;
                        }
                        let row = &rows[idx];
                        let est_h = (offsets[idx + 1] - y0).ceil();
                        let row_rect = egui::Rect::from_min_size(
                            egui::Pos2::new(canvas.min.x, (canvas.min.y + y0).floor()),
                            Vec2::new(total_w, est_h),
                        );

                        if row.left_kind == DiffLineKind::HunkHeader {
                            let hclip = row_rect.intersect(ui.clip_rect());
                            if hclip.is_positive() {
                                let cp = ui.painter().with_clip_rect(hclip);
                                cp.rect_filled(
                                    row_rect,
                                    egui::CornerRadius::ZERO,
                                    theme::MODIFIED_BG,
                                );
                                cp.text(
                                    egui::Pos2::new(row_rect.left() + 8.0, row_rect.center().y),
                                    egui::Align2::LEFT_CENTER,
                                    &row.left_text,
                                    egui::FontId::monospace(11.0),
                                    theme::ACCENT,
                                );
                            }
                            continue;
                        }

                        let (lbg, lfg, l_hi) = side_style(row.left_kind);
                        let (rbg, rfg, r_hi) = side_style(row.right_kind);
                        let l_job = build_diff_job(&row.left_text, &row.left_segments, lfg, l_hi, text_w);
                        let r_job = build_diff_job(&row.right_text, &row.right_segments, rfg, r_hi, text_w);

                        let l_rect = egui::Rect::from_min_size(row_rect.min, Vec2::new(col_w, est_h));
                        let r_rect = egui::Rect::from_min_size(
                            egui::Pos2::new(l_rect.max.x + gap, row_rect.min.y),
                            Vec2::new(col_w, est_h),
                        );
                        let l_resp = paint_selectable_diff_cell(ui, l_rect, gutter_w, pad_x, row.left_no, l_job, lbg);
                        let r_resp = paint_selectable_diff_cell(ui, r_rect, gutter_w, pad_x, row.right_no, r_job, rbg);
                        let lp = Path::new(app.left_path.trim()).join(&rel_path);
                        let rp = Path::new(app.right_path.trim()).join(&rel_path);
                        let l_txt_cm = row.left_text.clone();
                        let r_txt_cm = row.right_text.clone();
                        let u_cm = unified.clone();
                        let rel_cm = rel_path.clone();
                        let l_no = row.left_no.or(row.right_no);
                        let r_no = row.right_no.or(row.left_no);
                        l_resp.context_menu(|ui| {
                            if !l_txt_cm.is_empty() && ui.button("Copy line (A)").clicked() {
                                ui.ctx().copy_text(l_txt_cm.clone());
                                ui.close_menu();
                            }
                            if !u_cm.is_empty() && ui.button("Copy full diff").clicked() {
                                ui.ctx().copy_text(u_cm.clone());
                                ui.close_menu();
                            }
                            ui.separator();
                            crate::editors::show_file_context_menu(ui, Some(&lp), Some(&rp), &rel_cm, l_no);
                        });
                        r_resp.context_menu(|ui| {
                            if !r_txt_cm.is_empty() && ui.button("Copy line (B)").clicked() {
                                ui.ctx().copy_text(r_txt_cm.clone());
                                ui.close_menu();
                            }
                            if !u_cm.is_empty() && ui.button("Copy full diff").clicked() {
                                ui.ctx().copy_text(u_cm.clone());
                                ui.close_menu();
                            }
                            ui.separator();
                            crate::editors::show_file_context_menu(ui, Some(&lp), Some(&rp), &rel_cm, r_no);
                        });
                    }
                });
        }
    }
}


pub(super) fn side_style(kind: DiffLineKind) -> (Color32, Color32, Color32) {
    match kind {
        DiffLineKind::Delete => (
            theme::ERROR_BG,
            theme::ERROR,
            Color32::from_rgb(0x63, 0x26, 0x2c),
        ),
        DiffLineKind::Insert => (
            theme::ADDED_BG,
            theme::ADDED,
            Color32::from_rgb(0x1f, 0x57, 0x3b),
        ),
        _ => (Color32::TRANSPARENT, theme::TEXT, Color32::TRANSPARENT),
    }
}

pub(super) fn build_diff_job(
    text: &str,
    segments: &[DiffSegment],
    fg: Color32,
    hi_bg: Color32,
    max_width: f32,
) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.wrap = egui::text::TextWrapping {
        max_width,
        break_anywhere: true,
        ..Default::default()
    };
    if segments.is_empty() {
        let expanded = text.replace('\t', "    ");
        job.append(
            &expanded,
            0.0,
            egui::TextFormat {
                font_id: egui::FontId::monospace(12.0),
                color: fg,
                ..Default::default()
            },
        );
    } else {
        for seg in segments {
            let expanded = seg.text.replace('\t', "    ");
            job.append(
                &expanded,
                0.0,
                egui::TextFormat {
                    font_id: egui::FontId::monospace(12.0),
                    color: fg,
                    background: if seg.emphasized {
                        hi_bg
                    } else {
                        Color32::TRANSPARENT
                    },
                    ..Default::default()
                },
            );
        }
    }
    job
}

pub(super) fn paint_selectable_diff_cell(
    ui: &mut egui::Ui,
    rect: egui::Rect,
    gutter_w: f32,
    pad_x: f32,
    line_no: Option<usize>,
    job: LayoutJob,
    bg: Color32,
) -> egui::Response {
    let parent_clip = ui.clip_rect();
    let cell_clip = rect.intersect(parent_clip);
    if !cell_clip.is_positive() {
        return ui.allocate_response(Vec2::ZERO, egui::Sense::hover());
    }
    let clipped = ui.painter().with_clip_rect(cell_clip);
    if bg != Color32::TRANSPARENT {
        clipped.rect_filled(rect, egui::CornerRadius::ZERO, bg);
    }
    if let Some(n) = line_no {
        clipped.text(
            egui::Pos2::new(rect.left() + gutter_w - 2.0, rect.top() + 2.0),
            egui::Align2::RIGHT_TOP,
            format!("{n}"),
            egui::FontId::monospace(11.0),
            theme::MUTED,
        );
    }
    let text_rect = egui::Rect::from_min_max(
        egui::Pos2::new(rect.left() + gutter_w + pad_x, rect.top() + 1.0),
        egui::Pos2::new(rect.right() - 2.0, rect.bottom()),
    );
    let text_clip = text_rect.intersect(parent_clip);
    if !text_clip.is_positive() {
        return ui.allocate_response(Vec2::ZERO, egui::Sense::hover());
    }
    let mut cell_ui = ui.new_child(egui::UiBuilder::new().max_rect(text_rect));
    cell_ui.set_clip_rect(text_clip);
    cell_ui.add(egui::Label::new(job).selectable(true))
}

#[derive(Clone)]
pub(super) struct DiffLayoutCache {
    key: (String, bool, i32, usize),
    offsets: Vec<f32>,
    hunk_indices: Vec<usize>,
    total_h: f32,
}

pub(super) fn get_or_compute_diff_layout(
    ui: &egui::Ui,
    cache_id: &str,
    rel_path: &str,
    hunks_only: bool,
    rows: &[DiffRow],
    text_w: f32,
) -> std::sync::Arc<DiffLayoutCache> {
    let key = (rel_path.to_string(), hunks_only, text_w.round() as i32, rows.len());
    let id = egui::Id::new(cache_id);
    if let Some(cached) = ui.ctx().data_mut(|d| d.get_temp::<std::sync::Arc<DiffLayoutCache>>(id)) {
        if cached.key == key {
            return cached;
        }
    }

    let exact_mode = rows.len() <= 2_500;
    let glyph_w = ui.fonts(|f| f.glyph_width(&egui::FontId::monospace(12.0), 'W')).max(7.0);
    let line_h = ui.fonts(|f| f.row_height(&egui::FontId::monospace(12.0))).max(16.0);
    let chars_per_line = (text_w / glyph_w).floor().max(8.0) as usize;

    let mut offsets = Vec::with_capacity(rows.len() + 1);
    let mut hunk_indices = Vec::new();
    let mut acc_y = 0.0_f32;
    offsets.push(0.0);
    for (idx, row) in rows.iter().enumerate() {
        let h = if row.left_kind == DiffLineKind::HunkHeader {
            hunk_indices.push(idx);
            DIFF_ROW_H.ceil()
        } else if exact_mode {
            let (_, lfg, l_hi) = side_style(row.left_kind);
            let (_, rfg, r_hi) = side_style(row.right_kind);
            let lg = ui.fonts(|f| f.layout_job(build_diff_job(&row.left_text, &row.left_segments, lfg, l_hi, text_w)));
            let rg = ui.fonts(|f| f.layout_job(build_diff_job(&row.right_text, &row.right_segments, rfg, r_hi, text_w)));
            (lg.size().y.max(rg.size().y).max(DIFF_ROW_H - 4.0) + 4.0).ceil()
        } else {
            let lcols: usize = row.left_text.chars().map(|c| if c == '\t' { 4 } else { 1 }).sum();
            let rcols: usize = row.right_text.chars().map(|c| if c == '\t' { 4 } else { 1 }).sum();
            let ll = (lcols + chars_per_line - 1) / chars_per_line;
            let rl = (rcols + chars_per_line - 1) / chars_per_line;
            ((ll.max(rl).max(1) as f32 * line_h + 4.0).max(DIFF_ROW_H)).ceil()
        };
        acc_y += h;
        offsets.push(acc_y);
    }

    let built = std::sync::Arc::new(DiffLayoutCache {
        key,
        offsets,
        hunk_indices,
        total_h: acc_y.ceil(),
    });
    ui.ctx().data_mut(|d| d.insert_temp(id, built.clone()));
    built
}

pub(super) fn short_root_label(path: &str) -> String {
    let trimmed = path.trim().trim_end_matches(['\\', '/']);
    if trimmed.is_empty() {
        return "-".into();
    }
    trimmed
        .rsplit(['\\', '/'])
        .next()
        .filter(|s| !s.is_empty())
        .unwrap_or(trimmed)
        .to_string()
}

pub(super) fn paint_source_col_bar(
    ui: &mut egui::Ui,
    total_w: f32,
    col_w: f32,
    gap: f32,
    left_badge: &str,
    left_badge_col: Color32,
    left_badge_bg: Color32,
    left_label: &str,
    left_sub: &str,
    left_tip: &str,
    right_badge: &str,
    right_badge_col: Color32,
    right_badge_bg: Color32,
    right_label: &str,
    right_sub: &str,
    right_tip: &str,
) {
    let h = 22.0;
    let (bar, _) = ui.allocate_exact_size(Vec2::new(total_w, h), egui::Sense::hover());
    let l_rect = egui::Rect::from_min_size(bar.min, Vec2::new(col_w, h));
    let r_rect = egui::Rect::from_min_size(
        egui::Pos2::new(bar.min.x + col_w + gap, bar.min.y),
        Vec2::new(col_w, h),
    );
    let p = ui.painter();
    p.rect_filled(bar, egui::CornerRadius::ZERO, theme::SIDEBAR);
    p.line_segment(
        [
            egui::Pos2::new(bar.left(), bar.bottom() - 0.5),
            egui::Pos2::new(bar.right(), bar.bottom() - 0.5),
        ],
        egui::Stroke::new(1.0_f32, theme::BORDER),
    );
    p.line_segment(
        [
            egui::Pos2::new(l_rect.right() + gap * 0.5, bar.top()),
            egui::Pos2::new(l_rect.right() + gap * 0.5, bar.bottom()),
        ],
        egui::Stroke::new(1.0_f32, theme::BORDER),
    );

    for (sr, badge, bcol, bbg, label, sub, tip, id_salt) in [
        (l_rect, left_badge, left_badge_col, left_badge_bg, left_label, left_sub, left_tip, "src_hdr_l"),
        (r_rect, right_badge, right_badge_col, right_badge_bg, right_label, right_sub, right_tip, "src_hdr_r"),
    ] {
        let mut cui = ui.new_child(egui::UiBuilder::new().max_rect(sr.shrink2(Vec2::new(6.0, 2.0))));
        cui.set_clip_rect(sr);
        cui.push_id(id_salt, |ui| {
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                theme::badge(ui, badge, bcol, bbg);
                ui.label(RichText::new(label).strong().size(11.0).color(theme::TEXT));
                if !sub.is_empty() {
                    ui.add(
                        egui::Label::new(
                            RichText::new(sub).monospace().size(10.0).color(theme::MUTED),
                        )
                        .truncate(),
                    )
                    .on_hover_text(tip);
                }
            });
        });
    }
}

pub fn render_diff_body_with_sources(
    ui: &mut egui::Ui,
    diff: &crate::compare::FileDiffResult,
    mode: DiffMode,
    hunks_only: bool,
    inner_w: f32,
    pending_scroll_y: Option<f32>,
    left_badge: &str,
    left_label: &str,
    left_sub: &str,
    right_badge: &str,
    right_label: &str,
    right_sub: &str,
) {
    if mode == DiffMode::SideBySide && !diff.is_binary {
        let total_w = (inner_w - 22.0).floor().max(240.0);
        let gap = 2.0;
        let col_w = ((total_w - gap) * 0.5).floor().max(120.0);
        paint_source_col_bar(
            ui,
            total_w,
            col_w,
            gap,
            left_badge,
            theme::ACCENT,
            theme::MODIFIED_BG,
            left_label,
            left_sub,
            left_sub,
            right_badge,
            theme::ADDED,
            theme::ADDED_BG,
            right_label,
            right_sub,
            right_sub,
        );
    }
    render_diff_body(ui, diff, mode, hunks_only, inner_w, pending_scroll_y);
}

pub fn render_diff_body(
    ui: &mut egui::Ui,
    diff: &crate::compare::FileDiffResult,
    mode: DiffMode,
    hunks_only: bool,
    inner_w: f32,
    pending_scroll_y: Option<f32>,
) {
    if diff.is_binary {
        if let Some(ref note) = diff.note {
            ui.label(RichText::new(note).color(theme::MUTED).size(12.0));
        }
        return;
    }
    match mode {
        DiffMode::Unified => {
            ScrollArea::both()
                .id_salt("shared_unified_diff")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    for line in diff.unified.lines() {
                        let (fg, bg) = if line.starts_with("+++") || line.starts_with("---") {
                            (theme::MUTED, Color32::TRANSPARENT)
                        } else if line.starts_with("@@") {
                            (theme::ACCENT, theme::MODIFIED_BG)
                        } else if line.starts_with('+') {
                            (theme::ADDED, theme::ADDED_BG)
                        } else if line.starts_with('-') {
                            (theme::ERROR, theme::ERROR_BG)
                        } else {
                            (theme::TEXT, Color32::TRANSPARENT)
                        };
                        let (r, _) = ui.allocate_exact_size(
                            Vec2::new(inner_w.max(600.0), DIFF_ROW_H),
                            egui::Sense::hover(),
                        );
                        if bg != Color32::TRANSPARENT {
                            ui.painter().rect_filled(r, egui::CornerRadius::ZERO, bg);
                        }
                        ui.painter().text(
                            egui::Pos2::new(r.left() + 8.0, r.center().y),
                            egui::Align2::LEFT_CENTER,
                            line,
                            egui::FontId::monospace(12.0),
                            fg,
                        );
                    }
                });
        }
        DiffMode::SideBySide => {
            let rows: &[DiffRow] = if hunks_only && !diff.hunk_rows.is_empty() {
                &diff.hunk_rows
            } else {
                &diff.full_rows
            };
            if rows.is_empty() {
                ui.label(RichText::new("=").color(theme::MUTED));
                return;
            }
            let total_w = (inner_w - 22.0).floor().max(240.0);
            let gap = 2.0;
            let col_w = ((total_w - gap) * 0.5).floor().max(120.0);
            let gutter_w = 34.0;
            let pad_x = 6.0;
            let text_w = (col_w - gutter_w - pad_x - 2.0).floor().max(60.0);
            let layout = get_or_compute_diff_layout(
                ui,
                "shared_sbs_layout_cache",
                &diff.rel_path,
                hunks_only,
                rows,
                text_w,
            );
            let offsets = &layout.offsets;
            let acc_y = layout.total_h;
            let mut sa = ScrollArea::vertical()
                .id_salt("shared_virt_sbs_diff")
                .auto_shrink([false, false]);
            if let Some(ty) = pending_scroll_y {
                sa = sa.vertical_scroll_offset(ty);
            }
            sa.show_viewport(ui, |ui, viewport| {
                    let (canvas, _) = ui.allocate_exact_size(Vec2::new(total_w, acc_y), egui::Sense::hover());
                    let vp_top = (viewport.min.y - 120.0).max(0.0);
                    let vp_bot = viewport.max.y + 120.0;
                    let first = offsets.partition_point(|&y| y < vp_top).saturating_sub(1);
                    for idx in first..rows.len() {
                        let y0 = offsets[idx];
                        if y0 > vp_bot {
                            break;
                        }
                        let row = &rows[idx];
                        let est_h = (offsets[idx + 1] - y0).ceil();
                        let row_rect = egui::Rect::from_min_size(
                            egui::Pos2::new(canvas.min.x, (canvas.min.y + y0).floor()),
                            Vec2::new(total_w, est_h),
                        );
                        if row.left_kind == DiffLineKind::HunkHeader {
                            let hclip = row_rect.intersect(ui.clip_rect());
                            if hclip.is_positive() {
                                let cp = ui.painter().with_clip_rect(hclip);
                                cp.rect_filled(row_rect, egui::CornerRadius::ZERO, theme::MODIFIED_BG);
                                cp.text(
                                    egui::Pos2::new(row_rect.left() + 8.0, row_rect.center().y),
                                    egui::Align2::LEFT_CENTER,
                                    &row.left_text,
                                    egui::FontId::monospace(11.0),
                                    theme::ACCENT,
                                );
                            }
                            continue;
                        }
                        let (lbg, lfg, l_hi) = side_style(row.left_kind);
                        let (rbg, rfg, r_hi) = side_style(row.right_kind);
                        let l_job = build_diff_job(&row.left_text, &row.left_segments, lfg, l_hi, text_w);
                        let r_job = build_diff_job(&row.right_text, &row.right_segments, rfg, r_hi, text_w);
                        let l_rect = egui::Rect::from_min_size(row_rect.min, Vec2::new(col_w, est_h));
                        let r_rect = egui::Rect::from_min_size(egui::Pos2::new(l_rect.max.x + gap, row_rect.min.y), Vec2::new(col_w, est_h));
                        let _ = paint_selectable_diff_cell(ui, l_rect, gutter_w, pad_x, row.left_no, l_job, lbg);
                        let _ = paint_selectable_diff_cell(ui, r_rect, gutter_w, pad_x, row.right_no, r_job, rbg);
                    }
                });
        }
    }
}
