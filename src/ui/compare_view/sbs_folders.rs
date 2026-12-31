use super::*;

pub(super) fn render_compare_sbs_folders(
    app: &mut VersioningApp,
    ui: &mut egui::Ui,
    rect: egui::Rect,
) {
    let left_root = app.left_path.trim().to_string();
    let right_root = app.right_path.trim().to_string();
    let left_lbl = short_root_label(&left_root);
    let right_lbl = short_root_label(&right_root);
    let active_dir = app.compare_folder_drill_path.clone();
    let active_rel = active_dir.as_ref().map(|d| {
        d.strip_prefix(Path::new(&right_root))
            .or_else(|_| d.strip_prefix(Path::new(&left_root)))
            .map(|r| r.to_string_lossy().replace('\\', "/"))
            .unwrap_or_else(|_| d.to_string_lossy().replace('\\', "/"))
    });
    let source: Vec<crate::vcs_p4::StorageFolderStat> = if let Some(ref d) = active_dir {
        app.compare_folder_drill_cache
            .get(d)
            .cloned()
            .unwrap_or_default()
    } else {
        app.compare_storage_stats.clone()
    };
    let is_busy = app.compare_storage_busy || app.compare_folder_drill_busy;
    let total_left: u64 = source.iter().map(|s| s.left_size_bytes.unwrap_or(0)).sum();
    let total_right: u64 = source.iter().map(|s| s.size_bytes).sum();

    let mut drill_into: Option<std::path::PathBuf> = None;
    let mut drill_root = false;
    let mut do_refresh = false;
    let mut open_diff: Option<String> = None;

    egui::Frame::new()
        .fill(theme::PANEL)
        .stroke(egui::Stroke::new(1.0_f32, theme::BORDER))
        .inner_margin(egui::Margin::symmetric(12, 7))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    if is_busy {
                        ui.add(egui::Spinner::new().size(14.0).color(theme::ACCENT));
                    } else if icons::button(ui, Icon::Refresh, Vec2::splat(22.0), false, false, "Rescan folder A vs B").clicked() {
                        do_refresh = true;
                    }
                    let (dtxt, dcol) = if total_right > total_left {
                        (format!("▲ +{}", crate::vcs_p4::format_size_bytes(total_right - total_left)), theme::WARN)
                    } else if total_left > total_right {
                        (format!("▼ -{}", crate::vcs_p4::format_size_bytes(total_left - total_right)), theme::ADDED)
                    } else {
                        ("= 0 B".to_string(), theme::MUTED)
                    };
                    theme::badge(ui, &dtxt, dcol, theme::SIDEBAR);
                    ui.label(
                        RichText::new(format!(
                            "A {} → B {}",
                            crate::vcs_p4::format_size_bytes(total_left),
                            crate::vcs_p4::format_size_bytes(total_right)
                        ))
                        .monospace()
                        .size(10.5)
                        .color(theme::MUTED),
                    );
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 5.0;
                        if let Some(ref d) = active_dir {
                            if icons::button(ui, Icon::Up, Vec2::splat(20.0), false, false, "Naik ke folder parent (Backspace)").clicked() {
                                if let Some(par) = d.parent() {
                                    let par_s = par.to_string_lossy().trim_end_matches(&['\\', '/'][..]).to_string();
                                    let r_s = right_root.trim_end_matches(&['\\', '/'][..]);
                                    let l_s = left_root.trim_end_matches(&['\\', '/'][..]);
                                    if par_s.eq_ignore_ascii_case(r_s) || par_s.eq_ignore_ascii_case(l_s) {
                                        drill_root = true;
                                    } else {
                                        drill_into = Some(par.to_path_buf());
                                    }
                                } else {
                                    drill_root = true;
                                }
                            }
                        }
                        if ui
                            .add(
                                egui::Button::new(RichText::new("Root").strong().size(11.5).color(theme::ACCENT))
                                    .fill(Color32::TRANSPARENT),
                            )
                            .clicked()
                        {
                            drill_root = true;
                        }
                        if let Some(ref rel) = active_rel {
                            ui.label(RichText::new("›").size(12.0).color(theme::MUTED));
                            ui.add(
                                egui::Label::new(RichText::new(rel).strong().size(12.0).color(theme::TEXT))
                                    .truncate(),
                            );
                        }
                        ui.label(
                            RichText::new(format!("{} items", source.len()))
                                .monospace()
                                .size(10.0)
                                .color(theme::MUTED),
                        );
                    });
                });
            });
        });

    if is_busy {
        let done = app.storage_scan_done.load(Ordering::Relaxed);
        let total = app.storage_scan_total.load(Ordering::Relaxed);
        let elapsed = app
            .storage_scan_started
            .map(|t| t.elapsed().as_secs_f32())
            .unwrap_or(0.0);
        let pct_f = if total > 0 {
            (done as f32 / total as f32).clamp(0.05, 1.0)
        } else {
            0.08
        };
        let pct_i = (pct_f * 100.0).round() as u32;
        workspace_shell::render_progress_bar(
            ui,
            pct_f,
            &format!("Scanning A vs B • {pct_i}% ({done}/{total}) • {elapsed:.1}s"),
        );
        ui.ctx().request_repaint();
    }

    // Compact 1-line filter bar (All / Both / +B / -A)
    let both_cnt = source.iter().filter(|s| s.left_size_bytes.unwrap_or(0) > 0 && s.size_bytes > 0).count();
    let only_b_cnt = source.iter().filter(|s| s.left_size_bytes.unwrap_or(0) == 0 && s.size_bytes > 0).count();
    let only_a_cnt = source.iter().filter(|s| s.left_size_bytes.unwrap_or(0) > 0 && s.size_bytes == 0).count();
    egui::Frame::new()
        .fill(theme::SIDEBAR)
        .inner_margin(egui::Margin::symmetric(8, 4))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                for (m, label, col) in [
                    (0u8, format!("All {}", source.len()), theme::ACCENT),
                    (1u8, format!("Both {both_cnt}"), theme::ACCENT),
                    (2u8, format!("+B {only_b_cnt}"), theme::ADDED),
                    (3u8, format!("-A {only_a_cnt}"), theme::ERROR),
                ] {
                    let act = app.compare_storage_filter == m;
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
                                theme::PANEL
                            })
                            .stroke(egui::Stroke::new(1.0_f32, if act { col } else { theme::BORDER }))
                            .corner_radius(egui::CornerRadius::same(4))
                            .min_size(Vec2::new(0.0, 20.0)),
                        )
                        .clicked()
                    {
                        app.compare_storage_filter = m;
                    }
                }
            });
        });

    let hdr_h = 24.0;
    let (hdr_rect, _) = ui.allocate_exact_size(Vec2::new(rect.width(), hdr_h), egui::Sense::hover());
    ui.painter().rect_filled(hdr_rect, egui::CornerRadius::ZERO, theme::SIDEBAR);
    ui.painter().line_segment([hdr_rect.left_top(), hdr_rect.right_top()], egui::Stroke::new(1.0_f32, theme::BORDER));
    ui.painter().line_segment([hdr_rect.left_bottom(), hdr_rect.right_bottom()], egui::Stroke::new(1.0_f32, theme::BORDER));
    let center_w = 76.0_f32.min(hdr_rect.width() * 0.22);
    let side_w = (hdr_rect.width() - center_w) * 0.5;
    let left_end = hdr_rect.left() + side_w;
    let right_start = left_end + center_w;
    ui.painter().line_segment([egui::Pos2::new(left_end, hdr_rect.top()), egui::Pos2::new(left_end, hdr_rect.bottom())], egui::Stroke::new(1.0_f32, theme::BORDER));
    ui.painter().line_segment([egui::Pos2::new(right_start, hdr_rect.top()), egui::Pos2::new(right_start, hdr_rect.bottom())], egui::Stroke::new(1.0_f32, theme::BORDER));
    let hp = ui.painter();
    hp.text(egui::Pos2::new(hdr_rect.left() + 10.0, hdr_rect.center().y), egui::Align2::LEFT_CENTER, format!("A: {left_lbl}"), egui::FontId::monospace(10.0), theme::ACCENT);
    hp.text(egui::Pos2::new((left_end + right_start) * 0.5, hdr_rect.center().y), egui::Align2::CENTER_CENTER, "Δ", egui::FontId::monospace(10.0), theme::MUTED);
    hp.text(egui::Pos2::new(right_start + 10.0, hdr_rect.center().y), egui::Align2::LEFT_CENTER, format!("B: {right_lbl}"), egui::FontId::monospace(10.0), theme::ADDED);

    let mut filtered: Vec<&crate::vcs_p4::StorageFolderStat> = source
        .iter()
        .filter(|s| {
            let l = s.left_size_bytes.unwrap_or(0);
            let r = s.size_bytes;
            match app.compare_storage_filter {
                1 => l > 0 && r > 0,
                2 => l == 0 && r > 0,
                3 => l > 0 && r == 0,
                _ => true,
            }
        })
        .collect();
    // Folders first (common before exclusive), then files
    filtered.sort_by(|a, b| {
        let aboth = a.left_size_bytes.unwrap_or(0) > 0 && a.size_bytes > 0;
        let bboth = b.left_size_bytes.unwrap_or(0) > 0 && b.size_bytes > 0;
        let da = a.size_bytes.abs_diff(a.left_size_bytes.unwrap_or(0));
        let db = b.size_bytes.abs_diff(b.left_size_bytes.unwrap_or(0));
        a.is_file
            .cmp(&b.is_file)
            .then_with(|| (!aboth).cmp(&(!bboth)))
            .then_with(|| db.cmp(&da))
            .then_with(|| b.size_bytes.max(b.left_size_bytes.unwrap_or(0)).cmp(&a.size_bytes.max(a.left_size_bytes.unwrap_or(0))))
    });

    let body_top = ui.cursor().top();
    let body_rect = egui::Rect::from_min_max(egui::Pos2::new(rect.min.x, body_top), rect.max);
    let mut bui = ui.new_child(egui::UiBuilder::new().max_rect(body_rect));
    bui.set_clip_rect(body_rect);

    if filtered.is_empty() {
        bui.centered_and_justified(|ui| {
            ui.label(
                RichText::new(if is_busy {
                    "Scanning folder A vs B..."
                } else {
                    "No items in this folder — click Refresh"
                })
                .size(12.0)
                .color(theme::MUTED),
            );
        });
    } else {
        let row_h = 28.0;
        bui.spacing_mut().item_spacing.y = 0.0;
        ScrollArea::vertical()
            .id_salt("cmp_sbs_folders")
            .auto_shrink([false, false])
            .show_rows(&mut bui, row_h, filtered.len(), |ui, range| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for idx in range {
                    let st = filtered[idx];
                    let lb = st.left_size_bytes.unwrap_or(0);
                    let rb = st.size_bytes;
                    let (rrect, resp) = ui.allocate_exact_size(
                        Vec2::new(ui.available_width(), row_h),
                        egui::Sense::click(),
                    );
                    let cw = 76.0_f32.min(rrect.width() * 0.22);
                    let sw = (rrect.width() - cw) * 0.5;
                    let lx_end = rrect.left() + sw;
                    let rx_start = lx_end + cw;

                    if resp.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        ui.painter().rect_filled(rrect, egui::CornerRadius::ZERO, Color32::from_rgb(0x18, 0x1E, 0x26));
                    } else if lb == 0 {
                        ui.painter().rect_filled(
                            egui::Rect::from_min_max(egui::Pos2::new(rx_start, rrect.top()), rrect.max),
                            egui::CornerRadius::ZERO,
                            Color32::from_rgba_unmultiplied(30, 215, 96, 10),
                        );
                        ui.painter().rect_filled(
                            egui::Rect::from_min_size(egui::Pos2::new(rrect.right() - 2.5, rrect.top()), Vec2::new(2.5, rrect.height())),
                            egui::CornerRadius::ZERO,
                            theme::ADDED,
                        );
                    } else if rb == 0 {
                        ui.painter().rect_filled(
                            egui::Rect::from_min_max(rrect.min, egui::Pos2::new(lx_end, rrect.bottom())),
                            egui::CornerRadius::ZERO,
                            Color32::from_rgba_unmultiplied(248, 81, 73, 10),
                        );
                        ui.painter().rect_filled(
                            egui::Rect::from_min_size(rrect.min, Vec2::new(2.5, rrect.height())),
                            egui::CornerRadius::ZERO,
                            theme::ERROR,
                        );
                    }

                    ui.painter().line_segment([egui::Pos2::new(rrect.left(), rrect.bottom() - 0.5), egui::Pos2::new(rrect.right(), rrect.bottom() - 0.5)], egui::Stroke::new(0.5_f32, theme::BORDER));
                    ui.painter().line_segment([egui::Pos2::new(lx_end, rrect.top()), egui::Pos2::new(lx_end, rrect.bottom())], egui::Stroke::new(1.0_f32, theme::BORDER));
                    ui.painter().line_segment([egui::Pos2::new(rx_start, rrect.top()), egui::Pos2::new(rx_start, rrect.bottom())], egui::Stroke::new(1.0_f32, theme::BORDER));

                    let short_name = if let Some(ref rel) = active_rel {
                        let pref = format!("{rel}/");
                        st.name.strip_prefix(&pref).unwrap_or(&st.name)
                    } else {
                        &st.name
                    };
                    let ic = if st.is_file { Icon::Code } else { Icon::FolderOpen };

                    if lb > 0 {
                        let ir = egui::Rect::from_center_size(egui::Pos2::new(rrect.left() + 14.0, rrect.center().y), Vec2::splat(11.5));
                        icons::paint(ui.painter(), ir, ic, if rb == 0 { theme::ERROR } else { theme::ACCENT });
                        let lc = egui::Rect::from_min_max(egui::Pos2::new(rrect.left() + 25.0, rrect.top()), egui::Pos2::new((lx_end - 66.0).max(rrect.left() + 40.0), rrect.bottom()));
                        ui.painter().with_clip_rect(lc).text(egui::Pos2::new(lc.left(), rrect.center().y), egui::Align2::LEFT_CENTER, short_name, egui::FontId::proportional(11.5), theme::TEXT);
                        ui.painter().text(egui::Pos2::new(lx_end - 8.0, rrect.center().y), egui::Align2::RIGHT_CENTER, crate::vcs_p4::format_size_bytes(lb), egui::FontId::monospace(10.0), theme::MUTED);
                    } else {
                        ui.painter().text(egui::Pos2::new((rrect.left() + lx_end) * 0.5, rrect.center().y), egui::Align2::CENTER_CENTER, "·", egui::FontId::monospace(12.0), theme::BORDER);
                    }

                    let (dt, dc) = if lb == 0 {
                        ("+B".to_string(), theme::ADDED)
                    } else if rb == 0 {
                        ("-A".to_string(), theme::ERROR)
                    } else if rb > lb {
                        (format!("+{}", crate::vcs_p4::format_size_bytes(rb - lb)), theme::WARN)
                    } else if rb < lb {
                        (format!("-{}", crate::vcs_p4::format_size_bytes(lb - rb)), theme::ADDED)
                    } else {
                        ("=".to_string(), theme::MUTED)
                    };
                    ui.painter().text(egui::Pos2::new((lx_end + rx_start) * 0.5, rrect.center().y), egui::Align2::CENTER_CENTER, dt, egui::FontId::monospace(9.5), dc);

                    if rb > 0 {
                        let ir = egui::Rect::from_center_size(egui::Pos2::new(rx_start + 14.0, rrect.center().y), Vec2::splat(11.5));
                        icons::paint(ui.painter(), ir, ic, if lb == 0 { theme::ADDED } else { theme::ACCENT });
                        let rc = egui::Rect::from_min_max(egui::Pos2::new(rx_start + 25.0, rrect.top()), egui::Pos2::new((rrect.right() - 66.0).max(rx_start + 40.0), rrect.bottom()));
                        ui.painter().with_clip_rect(rc).text(egui::Pos2::new(rc.left(), rrect.center().y), egui::Align2::LEFT_CENTER, short_name, egui::FontId::proportional(11.5), theme::TEXT);
                        ui.painter().text(egui::Pos2::new(rrect.right() - 8.0, rrect.center().y), egui::Align2::RIGHT_CENTER, crate::vcs_p4::format_size_bytes(rb), egui::FontId::monospace(10.0), if lb == 0 { theme::ADDED } else { theme::MUTED });
                    } else {
                        ui.painter().text(egui::Pos2::new((rx_start + rrect.right()) * 0.5, rrect.center().y), egui::Align2::CENTER_CENTER, "·", egui::FontId::monospace(12.0), theme::BORDER);
                    }

                    if resp.clicked() {
                        if st.is_file {
                            open_diff = Some(st.name.clone());
                        } else {
                            drill_into = Some(st.path.clone());
                        }
                    }
                }
            });
    }

    if do_refresh {
        app.refresh_compare_storage();
    }
    if drill_root {
        app.compare_folder_drill_path = None;
        app.compare_storage_filter = 0;
        app.sync_compare_filter_to_folder(None);
        app.selected_file_diff = None;
        app.selected_compare_file = None;
    } else if let Some(d) = drill_into {
        app.open_compare_folder_drill(d);
    }
    if let Some(rel) = open_diff {
        app.load_compare_diff(rel);
    }
}

