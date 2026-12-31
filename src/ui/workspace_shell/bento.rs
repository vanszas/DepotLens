use eframe::egui::{self, Color32, RichText, Vec2};

use crate::theme;

pub fn render_horizontal_splitter(
    ui: &mut egui::Ui,
    _id_salt: &str,
    height: &mut f32,
    min_h: f32,
    max_h: f32,
    invert: bool,
    default_h: f32,
) {
    let w = ui.available_width().max(40.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 8.0), egui::Sense::drag() | egui::Sense::click());
    if resp.hovered() || resp.dragged() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
    }
    if resp.dragged() {
        let dy = resp.drag_delta().y;
        let delta = if invert { -dy } else { dy };
        *height = (*height + delta).clamp(min_h, max_h);
    }
    if resp.double_clicked() {
        *height = default_h.clamp(min_h, max_h);
    }
    let col = if resp.hovered() || resp.dragged() {
        theme::ACCENT
    } else {
        theme::BORDER
    };
    let cy = rect.center().y;
    ui.painter().line_segment(
        [egui::Pos2::new(rect.left() + 4.0, cy), egui::Pos2::new(rect.right() - 4.0, cy)],
        egui::Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 120)),
    );
    let pill = egui::Rect::from_center_size(rect.center(), Vec2::new(36.0, 3.0));
    ui.painter().rect_filled(pill, egui::CornerRadius::same(2), col);
    resp.on_hover_text("Drag to resize • Double-click to reset");
}

pub fn render_bento_phase_chart(
    ui: &mut egui::Ui,
    total_files: usize,
    total_size: &str,
    add_cnt: usize,
    edit_cnt: usize,
    del_cnt: usize,
    bars: &[(String, usize, usize, usize)],
    chart_h: f32,
) {
    egui::Frame::new()
        .fill(theme::PANEL)
        .stroke(egui::Stroke::new(1.0_f32, theme::BORDER))
        .corner_radius(egui::CornerRadius::same(12))
        .inner_margin(egui::Margin::symmetric(16, 12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(RichText::new("UPLOAD SCOPE").size(10.0).color(theme::MUTED));
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!("{total_files}"))
                                .strong()
                                .size(24.0)
                                .color(theme::TEXT),
                        );
                        ui.label(
                            RichText::new(format!("files  •  {total_size}"))
                                .monospace()
                                .size(11.5)
                                .color(theme::ACCENT),
                        );
                    });
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    for (lbl, col) in [
                        (format!("-{del_cnt} Del"), theme::ERROR),
                        (format!("M{edit_cnt} Edit"), theme::MODIFIED),
                        (format!("+{add_cnt} Add"), theme::ADDED),
                    ] {
                        egui::Frame::new()
                            .fill(Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 28))
                            .stroke(egui::Stroke::new(1.0_f32, col))
                            .corner_radius(egui::CornerRadius::same(10))
                            .inner_margin(egui::Margin::symmetric(8, 3))
                            .show(ui, |ui| {
                                ui.label(RichText::new(lbl).monospace().size(10.0).color(col));
                            });
                    }
                });
            });

            ui.add_space(10.0);
            let avail_w = ui.available_width().max(120.0);
            let (rect, _) = ui.allocate_exact_size(Vec2::new(avail_w, chart_h), egui::Sense::hover());
            let painter = ui.painter();

            if bars.is_empty() {
                painter.text(
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    "No upload phases queued",
                    egui::FontId::proportional(11.0),
                    theme::MUTED,
                );
                return;
            }

            let show = bars.len().min(8);
            let gap = 8.0;
            let col_w = ((rect.width() - gap * (show.saturating_sub(1) as f32)) / show as f32).max(16.0);
            let max_tot = bars
                .iter()
                .take(show)
                .map(|(_, a, e, d)| a + e + d)
                .max()
                .unwrap_or(1)
                .max(1) as f32;
            let bar_area_h = (chart_h - 18.0).max(20.0);

            for (i, (label, a, e, d)) in bars.iter().take(show).enumerate() {
                let x = rect.left() + i as f32 * (col_w + gap);
                let tot = (a + e + d) as f32;
                let col_h = (tot / max_tot * bar_area_h).max(4.0);
                let base_y = rect.top() + bar_area_h;

                // Background track
                let track = egui::Rect::from_min_max(
                    egui::Pos2::new(x, rect.top()),
                    egui::Pos2::new(x + col_w, base_y),
                );
                painter.rect_filled(track, egui::CornerRadius::same(4), theme::SIDEBAR);

                // Stacked segments (bottom: Add, middle: Edit, top: Delete)
                let mut cur_y = base_y;
                for (cnt, col) in [(*a, theme::ADDED), (*e, theme::MODIFIED), (*d, theme::ERROR)] {
                    if cnt == 0 || tot <= 0.0 {
                        continue;
                    }
                    let seg_h = (cnt as f32 / tot * col_h).max(2.0);
                    let top_y = (cur_y - seg_h).max(rect.top());
                    let seg = egui::Rect::from_min_max(
                        egui::Pos2::new(x, top_y),
                        egui::Pos2::new(x + col_w, cur_y),
                    );
                    painter.rect_filled(seg, egui::CornerRadius::same(3), col);
                    cur_y = top_y;
                }

                painter.text(
                    egui::Pos2::new(x + col_w * 0.5, rect.bottom() - 7.0),
                    egui::Align2::CENTER_CENTER,
                    label,
                    egui::FontId::monospace(9.5),
                    theme::MUTED,
                );
            }
        });
}

pub fn render_bento_eta_sparkline(
    ui: &mut egui::Ui,
    eta_human: &str,
    speed_mb_s: f64,
    ping_ms: Option<f64>,
    busy: bool,
    history: &[f64],
    custom_speed: &mut String,
    chart_h: f32,
) {
    egui::Frame::new()
        .fill(theme::SIDEBAR)
        .stroke(egui::Stroke::new(1.0_f32, theme::BORDER))
        .corner_radius(egui::CornerRadius::same(12))
        .inner_margin(egui::Margin::symmetric(16, 12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new("EST. UPLOAD TIME").size(10.0).color(theme::MUTED));
                if busy {
                    ui.add(egui::Spinner::new().size(11.0).color(theme::ACCENT));
                }
            });
            ui.label(
                RichText::new(eta_human)
                    .strong()
                    .size(22.0)
                    .color(theme::ACCENT),
            );

            ui.add_space(4.0);
            let spark_h = (chart_h - 24.0).max(26.0);
            let avail_w = ui.available_width().max(80.0);
            let (srect, _) = ui.allocate_exact_size(Vec2::new(avail_w, spark_h), egui::Sense::hover());
            let painter = ui.painter();
            painter.rect_filled(srect, egui::CornerRadius::same(6), theme::BG);

            if history.len() >= 2 {
                let min_v = history.iter().copied().fold(f64::INFINITY, f64::min);
                let max_v = history.iter().copied().fold(f64::NEG_INFINITY, f64::max);
                let span = (max_v - min_v).max(1.0);
                let pad_x = 6.0;
                let pad_y = 6.0;
                let iw = (srect.width() - pad_x * 2.0).max(1.0);
                let ih = (srect.height() - pad_y * 2.0).max(1.0);
                let pts: Vec<egui::Pos2> = history
                    .iter()
                    .enumerate()
                    .map(|(i, v)| {
                        let x = srect.left() + pad_x + iw * (i as f32 / (history.len() - 1) as f32);
                        let norm = ((*v - min_v) / span) as f32;
                        let y = srect.bottom() - pad_y - norm * ih;
                        egui::Pos2::new(x, y)
                    })
                    .collect();
                painter.add(egui::Shape::line(pts.clone(), egui::Stroke::new(1.7_f32, theme::ACCENT)));
                if let Some(&last) = pts.last() {
                    painter.circle_filled(last, 3.0, theme::ACCENT);
                }
            } else {
                let mid_y = srect.center().y;
                painter.line_segment(
                    [egui::Pos2::new(srect.left() + 8.0, mid_y), egui::Pos2::new(srect.right() - 8.0, mid_y)],
                    egui::Stroke::new(1.2_f32, theme::BORDER),
                );
                let msg = ping_ms
                    .map(|p| format!("Latest ping: {p:.0} ms"))
                    .unwrap_or_else(|| "Benchmarking server...".to_string());
                painter.text(
                    srect.center(),
                    egui::Align2::CENTER_CENTER,
                    msg,
                    egui::FontId::monospace(9.5),
                    theme::MUTED,
                );
            }

            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let ping_lbl = ping_ms
                    .map(|p| format!("{p:.0} ms"))
                    .unwrap_or_else(|| "Auto".to_string());
                ui.label(RichText::new(format!("{ping_lbl} •")).monospace().size(10.0).color(theme::ADDED));
                ui.add_sized(
                    Vec2::new(42.0, 18.0),
                    egui::TextEdit::singleline(custom_speed).hint_text(format!("{speed_mb_s:.1}")),
                )
                .on_hover_text("Leave blank to use automatic server benchmark, or enter your real upload speed in MB/s.");
                ui.label(RichText::new("MB/s").monospace().size(10.0).color(theme::MUTED));
            });
        });
}

pub fn render_pill_tabs<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    active: &mut T,
    items: &[(T, String, &'static str)],
) -> bool {
    let mut changed = false;
    egui::Frame::new()
        .fill(theme::SIDEBAR)
        .stroke(egui::Stroke::new(1.0_f32, theme::BORDER))
        .corner_radius(egui::CornerRadius::same(16))
        .inner_margin(egui::Margin::same(3))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                for (val, label, tip) in items {
                    let is_act = *active == *val;
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new(label)
                                    .strong()
                                    .size(11.0)
                                    .color(if is_act { theme::BG } else { theme::MUTED }),
                            )
                            .fill(if is_act { theme::ACCENT } else { Color32::TRANSPARENT })
                            .stroke(egui::Stroke::NONE)
                            .corner_radius(egui::CornerRadius::same(13))
                            .min_size(Vec2::new(0.0, 24.0)),
                        )
                        .on_hover_text(*tip)
                        .clicked()
                        && *active != *val
                    {
                        *active = *val;
                        changed = true;
                    }
                }
            });
        });
    changed
}

pub fn paint_floating_table_row(
    ui: &egui::Ui,
    rect: egui::Rect,
    selected: bool,
    hovered: bool,
) {
    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let card_rect = rect.shrink2(Vec2::new(0.0, 2.0));
    if selected {
        ui.painter().rect_filled(card_rect, egui::CornerRadius::same(6), Color32::from_rgb(24, 24, 30));
        ui.painter().rect_stroke(
            card_rect,
            egui::CornerRadius::same(6),
            egui::Stroke::new(1.0_f32, theme::ACCENT),
            egui::StrokeKind::Inside,
        );
    } else if hovered {
        ui.painter().rect_filled(card_rect, egui::CornerRadius::same(6), Color32::from_rgb(19, 19, 24));
        ui.painter().rect_stroke(
            card_rect,
            egui::CornerRadius::same(6),
            egui::Stroke::new(1.0_f32, theme::BORDER),
            egui::StrokeKind::Inside,
        );
    } else {
        ui.painter().line_segment(
            [
                egui::Pos2::new(rect.left() + 8.0, rect.bottom() - 1.0),
                egui::Pos2::new(rect.right() - 8.0, rect.bottom() - 1.0),
            ],
            egui::Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 10)),
        );
    }
}

pub fn read_image_dimensions(path: &std::path::Path) -> Option<(u32, u32)> {
    let data = std::fs::read(path).ok()?;
    if data.len() >= 24 && &data[0..8] == b"\x89PNG\r\n\x1a\n" {
        let w = u32::from_be_bytes([data[16], data[17], data[18], data[19]]);
        let h = u32::from_be_bytes([data[20], data[21], data[22], data[23]]);
        return Some((w, h));
    }
    if data.len() >= 26 && &data[0..2] == b"BM" {
        let w = i32::from_le_bytes([data[18], data[19], data[20], data[21]]).unsigned_abs();
        let h = i32::from_le_bytes([data[22], data[23], data[24], data[25]]).unsigned_abs();
        return Some((w, h));
    }
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    if ext == "tga" && data.len() >= 18 {
        let w = u16::from_le_bytes([data[12], data[13]]) as u32;
        let h = u16::from_le_bytes([data[14], data[15]]) as u32;
        if w > 0 && h > 0 {
            return Some((w, h));
        }
    }
    if (ext == "jpg" || ext == "jpeg") && data.len() >= 4 && data[0] == 0xFF && data[1] == 0xD8 {
        let mut i = 2usize;
        while i + 9 < data.len() {
            if data[i] != 0xFF {
                i += 1;
                continue;
            }
            let marker = data[i + 1];
            if marker == 0xC0 || marker == 0xC2 {
                let h = u16::from_be_bytes([data[i + 5], data[i + 6]]) as u32;
                let w = u16::from_be_bytes([data[i + 7], data[i + 8]]) as u32;
                return Some((w, h));
            }
            if marker == 0xD8 || marker == 0xD9 || marker == 0x01 {
                i += 2;
                continue;
            }
            let seg_len = u16::from_be_bytes([data[i + 2], data[i + 3]]) as usize;
            if seg_len < 2 {
                break;
            }
            i += 2 + seg_len;
        }
    }
    None
}

pub fn render_binary_asset_diff_card(
    ui: &mut egui::Ui,
    rel_path: &str,
    left_path: Option<&std::path::Path>,
    right_path: Option<&std::path::Path>,
    left_size: Option<u64>,
    right_size: Option<u64>,
) {
    let ext = rel_path.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    let is_img = matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "bmp" | "tga" | "webp");
    let is_ue = matches!(ext.as_str(), "uasset" | "umap" | "ubulk" | "uptnl");
    let kind_lbl = if is_img {
        "IMAGE ASSET"
    } else if is_ue {
        "UE5 ASSET"
    } else {
        "BINARY FILE"
    };
    let ls = left_size.unwrap_or(0);
    let rs = right_size.unwrap_or(0);
    let delta = rs as i128 - ls as i128;
    let delta_pct = if ls > 0 {
        format!("{:+.1}%", (delta as f64 / ls as f64) * 100.0)
    } else if rs > 0 {
        "NEW".to_string()
    } else {
        "0%".to_string()
    };
    let delta_col = if delta > 0 {
        theme::WARN
    } else if delta < 0 {
        theme::ADDED
    } else {
        theme::MUTED
    };
    let left_dim = if is_img { left_path.and_then(read_image_dimensions) } else { None };
    let right_dim = if is_img { right_path.and_then(read_image_dimensions) } else { None };

    egui::Frame::new()
        .fill(theme::PANEL)
        .stroke(egui::Stroke::new(1.0_f32, theme::BORDER))
        .corner_radius(egui::CornerRadius::same(8))
        .inner_margin(egui::Margin::same(16))
        .show(ui, |ui| {
            ui.set_max_width(560.0);
            ui.horizontal(|ui| {
                theme::badge(ui, kind_lbl, theme::ACCENT, theme::NAV_ACTIVE_BG);
                ui.add(egui::Label::new(RichText::new(rel_path).monospace().strong().size(12.0).color(theme::TEXT)).truncate());
            });
            ui.add_space(12.0);
            ui.columns(2, |cols| {
                egui::Frame::new()
                    .fill(theme::SIDEBAR)
                    .stroke(egui::Stroke::new(1.0_f32, theme::BORDER))
                    .corner_radius(egui::CornerRadius::same(6))
                    .inner_margin(egui::Margin::same(12))
                    .show(&mut cols[0], |ui| {
                        ui.label(RichText::new("BEFORE (A)").size(9.5).color(theme::MUTED));
                        ui.label(RichText::new(crate::vcs_p4::format_size_bytes(ls)).monospace().strong().size(16.0).color(theme::TEXT));
                        if let Some((w, h)) = left_dim {
                            ui.label(RichText::new(format!("{w} x {h} px")).monospace().size(10.5).color(theme::MUTED));
                        }
                        if let Some(lp) = left_path {
                            ui.add_space(4.0);
                            if ui.small_button("Open Before").clicked() {
                                let _ = std::process::Command::new("explorer").arg(lp).spawn();
                            }
                        }
                    });
                egui::Frame::new()
                    .fill(theme::SIDEBAR)
                    .stroke(egui::Stroke::new(1.0_f32, theme::BORDER))
                    .corner_radius(egui::CornerRadius::same(6))
                    .inner_margin(egui::Margin::same(12))
                    .show(&mut cols[1], |ui| {
                        ui.label(RichText::new("AFTER (B)").size(9.5).color(theme::MUTED));
                        ui.label(RichText::new(crate::vcs_p4::format_size_bytes(rs)).monospace().strong().size(16.0).color(theme::TEXT));
                        if let Some((w, h)) = right_dim {
                            ui.label(RichText::new(format!("{w} x {h} px")).monospace().size(10.5).color(theme::MUTED));
                        }
                        if let Some(rp) = right_path {
                            ui.add_space(4.0);
                            if ui.small_button("Open After").clicked() {
                                let _ = std::process::Command::new("explorer").arg(rp).spawn();
                            }
                        }
                    });
            });
            ui.add_space(10.0);
            let sign = if delta >= 0 { "+" } else { "-" };
            ui.label(
                RichText::new(format!(
                    "Delta: {sign}{} ({delta_pct})",
                    crate::vcs_p4::format_size_bytes(delta.unsigned_abs() as u64)
                ))
                .monospace()
                .strong()
                .size(11.5)
                .color(delta_col),
            );
            let max_s = ls.max(rs).max(1) as f32;
            let bar_w = ui.available_width().max(120.0);
            let (rect, _) = ui.allocate_exact_size(Vec2::new(bar_w, 8.0), egui::Sense::hover());
            ui.painter().rect_filled(rect, egui::CornerRadius::same(4), theme::SIDEBAR);
            let after_w = (rs as f32 / max_s) * bar_w;
            ui.painter().rect_filled(
                egui::Rect::from_min_size(rect.min, Vec2::new(after_w.max(2.0), rect.height())),
                egui::CornerRadius::same(4),
                delta_col,
            );
        });
}
