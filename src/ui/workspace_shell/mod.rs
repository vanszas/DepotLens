use eframe::egui::{self, Color32, RichText, UiBuilder, Vec2};

use crate::app::CompareFilter;
use crate::compare::format_bytes;
use crate::theme;
use crate::ui::icons::{self, Icon};

pub fn fmt_compact(n: usize) -> String {
    if n >= 1000 {
        format!("{:.1}k", n as f64 / 1000.0)
    } else {
        n.to_string()
    }
}

pub fn size_color(bytes: u64) -> Color32 {
    if bytes >= 100 * 1024 * 1024 {
        theme::ERROR
    } else if bytes >= 10 * 1024 * 1024 {
        theme::WARN
    } else {
        theme::MUTED
    }
}

pub fn render_progress_bar(ui: &mut egui::Ui, pct: f32, info: &str) {
    egui::Frame::new()
        .fill(theme::PANEL)
        .inner_margin(egui::Margin::symmetric(10, 3))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new(info)
                            .monospace()
                            .size(11.0)
                            .color(theme::ACCENT),
                    );
                    let bw = ui.available_width().max(60.0);
                    ui.add(
                        egui::ProgressBar::new(pct)
                            .fill(theme::ACCENT)
                            .desired_height(5.0)
                            .desired_width(bw)
                            .corner_radius(egui::CornerRadius::same(4)),
                    );
                });
            });
        });
}

pub fn render_split_pane(
    ui: &mut egui::Ui,
    id_salt: &str,
    ratio: &mut f32,
    min_left: f32,
) -> (egui::Rect, egui::Rect) {
    let avail_w = ui.available_width();
    let avail_h = ui.available_height().max(180.0);
    let grip = 8.0;
    let (_, full_rect) = ui.allocate_space(Vec2::new(avail_w, avail_h));

    let r = (*ratio).clamp(0.16, 0.78);
    let max_left = (avail_w - grip - 200.0).max(min_left);
    let left_w = ((avail_w - grip) * r).clamp(min_left, max_left);
    let left_rect = egui::Rect::from_min_size(full_rect.min, Vec2::new(left_w, avail_h));
    let handle_rect = egui::Rect::from_min_size(
        egui::Pos2::new(left_rect.max.x, full_rect.min.y),
        Vec2::new(grip, avail_h),
    );
    let right_rect = egui::Rect::from_min_size(
        egui::Pos2::new(handle_rect.max.x, full_rect.min.y),
        Vec2::new((avail_w - left_w - grip).max(160.0), avail_h),
    );

    ui.painter().rect_filled(left_rect, egui::CornerRadius::ZERO, theme::SIDEBAR);
    ui.painter().rect_filled(right_rect, egui::CornerRadius::ZERO, theme::BG);

    let h_resp = ui.interact(handle_rect, ui.id().with(id_salt), egui::Sense::click_and_drag());
    if h_resp.hovered() || h_resp.dragged() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
    }
    if h_resp.dragged() {
        let nl = (left_w + h_resp.drag_delta().x).clamp(min_left, max_left);
        *ratio = nl / (avail_w - grip).max(1.0);
        ui.ctx().request_repaint();
    }
    let active = h_resp.hovered() || h_resp.dragged();
    let line_col = if active { theme::ACCENT } else { theme::BORDER };
    let stroke_w = if active { 2.0_f32 } else { 1.0_f32 };
    ui.painter().line_segment(
        [
            egui::Pos2::new(handle_rect.center().x, handle_rect.top()),
            egui::Pos2::new(handle_rect.center().x, handle_rect.bottom()),
        ],
        egui::Stroke::new(stroke_w, line_col),
    );
    let mid_y = handle_rect.center().y;
    let grip_col = if active { theme::ACCENT } else { theme::MUTED };
    ui.painter().rect_filled(
        egui::Rect::from_center_size(egui::Pos2::new(handle_rect.center().x, mid_y), Vec2::new(3.0, 28.0)),
        egui::CornerRadius::same(2),
        grip_col,
    );
    (left_rect, right_rect)
}

pub fn paint_interactive_row_bg(
    ui: &egui::Ui,
    rect: egui::Rect,
    selected: bool,
    hovered: bool,
) {
    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if selected {
        ui.painter()
            .rect_filled(rect, egui::CornerRadius::same(3), Color32::from_rgb(24, 24, 30));
        ui.painter().rect_filled(
            egui::Rect::from_min_size(rect.min, Vec2::new(2.5, rect.height())),
            egui::CornerRadius::ZERO,
            theme::ACCENT,
        );
    } else if hovered {
        ui.painter()
            .rect_filled(rect, egui::CornerRadius::same(3), Color32::from_rgb(19, 19, 24));
        ui.painter().rect_filled(
            egui::Rect::from_min_size(rect.min, Vec2::new(2.0, rect.height())),
            egui::CornerRadius::ZERO,
            Color32::from_rgba_unmultiplied(244, 244, 245, 90),
        );
    }
}

pub fn render_status_filter_pills(
    ui: &mut egui::Ui,
    active: &mut CompareFilter,
    counts: (usize, usize, usize, usize),
) -> bool {
    let (mod_cnt, add_cnt, del_cnt, total_cnt) = counts;
    let mut changed = false;
    for (f, label, col, tip) in [
        (CompareFilter::Modified, format!("M {mod_cnt}"), theme::MODIFIED, "Modified"),
        (CompareFilter::OnlyRight, format!("+{add_cnt}"), theme::ADDED, "Added"),
        (CompareFilter::OnlyLeft, format!("-{del_cnt}"), theme::ERROR, "Deleted / Removed"),
        (CompareFilter::Changed, format!("All {total_cnt}"), theme::ACCENT, "All changed"),
    ] {
        let act = *active == f;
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
            && *active != f
        {
            *active = f;
            changed = true;
        }
    }
    changed
}

pub fn render_scope_pills(
    ui: &mut egui::Ui,
    active_scope: &mut String,
    pills: &[(String, usize)],
) -> bool {
    if pills.len() <= 1 {
        return false;
    }
    let mut pick: Option<String> = None;
    let cur = active_scope.clone();
    egui::Frame::new()
        .fill(theme::SIDEBAR)
        .inner_margin(egui::Margin::symmetric(8, 4))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(4.0, 3.0);
                let sum: usize = pills.iter().map(|(_, c)| *c).sum();
                let all_act = cur.is_empty();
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
                    pick = Some(String::new());
                }
                for (name, cnt) in pills.iter().take(8) {
                    let is_act = cur == *name;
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
                        pick = Some(if is_act { String::new() } else { name.clone() });
                    }
                }
            });
        });
    if let Some(s) = pick {
        *active_scope = s;
        return true;
    }
    false
}

pub fn render_sub_scope_pills(
    ui: &mut egui::Ui,
    active_sub: &mut String,
    pills: &[(String, usize)],
) -> bool {
    if pills.len() <= 1 {
        return false;
    }
    let mut pick: Option<String> = None;
    let cur = active_sub.clone();
    egui::Frame::new()
        .fill(theme::BG)
        .inner_margin(egui::Margin::symmetric(8, 3))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(4.0, 2.0);
                let all_act = cur.is_empty();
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
                    pick = Some(String::new());
                }
                for (name, cnt) in pills.iter().take(8) {
                    let is_act = cur == *name;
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
                        pick = Some(if is_act { String::new() } else { name.clone() });
                    }
                }
            });
        });
    if let Some(s) = pick {
        *active_sub = s;
        return true;
    }
    false
}

pub fn render_list_footer(
    ui: &mut egui::Ui,
    rect: egui::Rect,
    left_label: &str,
    rev_cnt: usize,
    hide_reviewed: &mut bool,
    show_copy: bool,
    copy_tip: &str,
) -> (bool, bool) {
    let mut fui = ui.new_child(UiBuilder::new().max_rect(rect));
    fui.set_clip_rect(rect);
    fui.painter().rect_filled(rect, egui::CornerRadius::ZERO, theme::PANEL);
    fui.painter().line_segment(
        [rect.left_top(), rect.right_top()],
        egui::Stroke::new(1.0_f32, theme::BORDER),
    );
    let inner_fr = rect.shrink2(Vec2::new(8.0, 2.0));
    let mut fri = fui.new_child(UiBuilder::new().max_rect(inner_fr));
    let mut toggled_hide = false;
    let mut clicked_copy = false;
    fri.horizontal_centered(|ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            if icons::button(ui, Icon::EyeOff, Vec2::splat(18.0), *hide_reviewed, false, "Hide reviewed").clicked() {
                *hide_reviewed = !*hide_reviewed;
                toggled_hide = true;
            }
            if show_copy && icons::button(ui, Icon::Copy, Vec2::splat(18.0), false, false, copy_tip).clicked() {
                clicked_copy = true;
            }
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.label(
                    RichText::new(left_label)
                        .monospace()
                        .size(10.0)
                        .color(if rev_cnt > 0 { theme::ADDED } else { theme::MUTED }),
                );
            });
        });
    });
    (toggled_hide, clicked_copy)
}

pub struct FileRowSpec<'a> {
    pub tag: &'static str,
    pub col: Color32,
    pub name: &'a str,
    pub dir: &'a str,
    pub is_sel: bool,
    pub is_rev: bool,
    pub show_sizes: bool,
    pub primary_size: Option<u64>,
    pub left_size: Option<u64>,
    pub right_size: Option<u64>,
}

pub fn paint_file_row(
    ui: &mut egui::Ui,
    cb_id: egui::Id,
    row_h: f32,
    spec: &FileRowSpec<'_>,
) -> (egui::Response, bool) {
    let (rrect, resp) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), row_h),
        egui::Sense::click(),
    );
    let is_hov = resp.hovered();
    if is_hov {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let bg = if spec.is_sel {
        Color32::from_rgb(0x18, 0x24, 0x33)
    } else if is_hov {
        Color32::from_rgb(0x18, 0x1E, 0x26)
    } else {
        Color32::TRANSPARENT
    };
    if bg != Color32::TRANSPARENT {
        ui.painter().rect_filled(rrect, egui::CornerRadius::ZERO, bg);
    }
    if spec.is_sel {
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
    ui.painter().line_segment(
        [
            egui::Pos2::new(rrect.left(), rrect.bottom() - 0.5),
            egui::Pos2::new(rrect.right(), rrect.bottom() - 0.5),
        ],
        egui::Stroke::new(0.5_f32, theme::BORDER),
    );

    let cb_rect = egui::Rect::from_center_size(
        egui::Pos2::new(rrect.left() + 14.0, rrect.center().y),
        Vec2::splat(14.0),
    );
    let cb_resp = ui.interact(cb_rect.expand(4.0), cb_id, egui::Sense::click());
    ui.painter().rect(
        cb_rect,
        egui::CornerRadius::same(3),
        if spec.is_rev {
            Color32::from_rgba_unmultiplied(30, 215, 96, 48)
        } else {
            theme::SIDEBAR
        },
        egui::Stroke::new(1.0_f32, if spec.is_rev { theme::ADDED } else { theme::MUTED }),
        egui::StrokeKind::Inside,
    );
    if spec.is_rev {
        icons::paint_check(ui.painter(), cb_rect.shrink(1.5), theme::ADDED);
    }

    let b_rect = egui::Rect::from_center_size(
        egui::Pos2::new(rrect.left() + 34.0, rrect.center().y),
        Vec2::splat(16.0),
    );
    ui.painter().rect_filled(
        b_rect,
        egui::CornerRadius::same(3),
        Color32::from_rgba_unmultiplied(spec.col.r(), spec.col.g(), spec.col.b(), 36),
    );
    ui.painter().text(
        b_rect.center(),
        egui::Align2::CENTER_CENTER,
        spec.tag,
        egui::FontId::monospace(10.5),
        spec.col,
    );

    let right_pad = if spec.show_sizes { 74.0 } else { 8.0 };
    let text_rect = egui::Rect::from_min_max(
        egui::Pos2::new(rrect.left() + 48.0, rrect.top()),
        egui::Pos2::new((rrect.right() - right_pad).max(rrect.left() + 60.0), rrect.bottom()),
    );
    let cp = ui.painter().with_clip_rect(text_rect);
    cp.text(
        egui::Pos2::new(text_rect.left(), text_rect.top() + 10.0),
        egui::Align2::LEFT_CENTER,
        spec.name,
        egui::FontId::proportional(12.0),
        if spec.is_sel {
            Color32::WHITE
        } else if spec.is_rev {
            theme::MUTED
        } else {
            theme::TEXT
        },
    );
    cp.text(
        egui::Pos2::new(text_rect.left(), text_rect.top() + 25.0),
        egui::Align2::LEFT_CENTER,
        spec.dir,
        egui::FontId::monospace(10.0),
        theme::MUTED,
    );

    if spec.show_sizes {
        if let Some(sz) = spec.primary_size {
            ui.painter().text(
                egui::Pos2::new(rrect.right() - 8.0, rrect.top() + 10.0),
                egui::Align2::RIGHT_CENTER,
                format_bytes(sz),
                egui::FontId::monospace(10.0),
                size_color(sz),
            );
        }
        if let (Some(ls), Some(rs)) = (spec.left_size, spec.right_size) {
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

    (resp, cb_resp.clicked())
}

mod bento;
mod storage;
pub use bento::*;
pub use storage::*;
