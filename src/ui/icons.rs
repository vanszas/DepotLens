use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, Response, Sense, Stroke, Vec2};

use crate::theme;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Overview,
    Perforce,
    Compare,
    Mcp,
    Folder,
    FolderOpen,
    Swap,
    Play,
    Stop,
    Refresh,
    Copy,
    OpenExt,
    ExpandAll,
    CollapseAll,
    Search,
    SideBySide,
    Unified,
    Hunk,
    Hash,
    Ignore,
    Changed,
    Modified,
    Added,
    Removed,
    Binary,
    Code,
    Eol,
    All,
    Edit,
    Check,
    EyeOff,
    Project,
    Engine,
    Depot,
    Team,
    History,
    Info,
    Prev,
    Next,
    Up,
    Down,
    ZoomIn,
    ZoomOut,
    Settings,
    Size,
    SortSize,
    Storage,
    Lock,
    Unlock,
    Upload,
    Undo,
    More,
    Plus,
    Terminal,
}

/// Paint a crisp custom vector icon centered inside `rect`.
pub fn paint(painter: &egui::Painter, rect: Rect, icon: Icon, color: Color32) {
    let c = rect.center();
    let s = rect.width().min(rect.height()) * 0.5;
    let stroke = Stroke::new((s * 0.22).clamp(1.2, 2.0), color);

    match icon {
        Icon::Overview => {
            let g = s * 0.14;
            let sz = s * 0.72;
            let r = CornerRadius::same(2);
            painter.rect_filled(Rect::from_min_size(Pos2::new(c.x - sz - g, c.y - sz - g), Vec2::splat(sz)), r, color);
            painter.rect_filled(Rect::from_min_size(Pos2::new(c.x + g, c.y - sz - g), Vec2::splat(sz)), r, color);
            painter.rect_filled(Rect::from_min_size(Pos2::new(c.x - sz - g, c.y + g), Vec2::splat(sz)), r, color);
            painter.rect_filled(Rect::from_min_size(Pos2::new(c.x + g, c.y + g), Vec2::splat(sz)), r, color);
        }
        Icon::Perforce => {
            let pts = vec![
                Pos2::new(c.x, c.y - s * 0.85),
                Pos2::new(c.x + s * 0.72, c.y - s * 0.52),
                Pos2::new(c.x + s * 0.62, c.y + s * 0.20),
                Pos2::new(c.x, c.y + s * 0.88),
                Pos2::new(c.x - s * 0.62, c.y + s * 0.20),
                Pos2::new(c.x - s * 0.72, c.y - s * 0.52),
            ];
            painter.add(egui::Shape::closed_line(pts, stroke));
            painter.line_segment([Pos2::new(c.x, c.y - s * 0.35), Pos2::new(c.x, c.y + s * 0.35)], stroke);
            painter.line_segment([Pos2::new(c.x - s * 0.3, c.y - s * 0.05), Pos2::new(c.x + s * 0.3, c.y - s * 0.05)], stroke);
        }
        Icon::Compare => {
            let r = Rect::from_center_size(c, Vec2::new(s * 1.65, s * 1.4));
            painter.rect_stroke(r, CornerRadius::same(2), stroke, egui::StrokeKind::Inside);
            painter.line_segment([Pos2::new(c.x, r.top()), Pos2::new(c.x, r.bottom())], stroke);
            painter.line_segment([Pos2::new(r.left() + s * 0.25, c.y - s * 0.22), Pos2::new(c.x - s * 0.2, c.y - s * 0.22)], stroke);
            painter.line_segment([Pos2::new(c.x + s * 0.2, c.y + s * 0.22), Pos2::new(r.right() - s * 0.25, c.y + s * 0.22)], stroke);
        }
        Icon::Mcp => {
            let top = Pos2::new(c.x, c.y - s * 0.72);
            let bl = Pos2::new(c.x - s * 0.68, c.y + s * 0.52);
            let br = Pos2::new(c.x + s * 0.68, c.y + s * 0.52);
            painter.line_segment([top, bl], stroke);
            painter.line_segment([top, br], stroke);
            painter.line_segment([bl, br], stroke);
            painter.circle_filled(top, s * 0.24, color);
            painter.circle_filled(bl, s * 0.24, color);
            painter.circle_filled(br, s * 0.24, color);
        }
        Icon::Folder => {
            let body = Rect::from_min_max(Pos2::new(c.x - s * 0.85, c.y - s * 0.42), Pos2::new(c.x + s * 0.85, c.y + s * 0.68));
            let tab = Rect::from_min_max(Pos2::new(c.x - s * 0.85, c.y - s * 0.68), Pos2::new(c.x - s * 0.1, c.y - s * 0.35));
            painter.rect_filled(tab, CornerRadius::same(1), color);
            painter.rect_stroke(body, CornerRadius::same(2), stroke, egui::StrokeKind::Inside);
        }
        Icon::FolderOpen => {
            let tab = Rect::from_min_max(Pos2::new(c.x - s * 0.85, c.y - s * 0.65), Pos2::new(c.x - s * 0.12, c.y - s * 0.35));
            painter.rect_filled(tab, CornerRadius::same(1), color);
            let pts = vec![
                Pos2::new(c.x - s * 0.85, c.y - s * 0.38),
                Pos2::new(c.x + s * 0.72, c.y - s * 0.38),
                Pos2::new(c.x + s * 0.88, c.y + s * 0.65),
                Pos2::new(c.x - s * 0.68, c.y + s * 0.65),
            ];
            painter.add(egui::Shape::closed_line(pts, stroke));
        }
        Icon::Swap => {
            painter.line_segment([Pos2::new(c.x - s * 0.7, c.y - s * 0.28), Pos2::new(c.x + s * 0.7, c.y - s * 0.28)], stroke);
            painter.line_segment([Pos2::new(c.x + s * 0.4, c.y - s * 0.56), Pos2::new(c.x + s * 0.72, c.y - s * 0.28)], stroke);
            painter.line_segment([Pos2::new(c.x + s * 0.7, c.y + s * 0.28), Pos2::new(c.x - s * 0.7, c.y + s * 0.28)], stroke);
            painter.line_segment([Pos2::new(c.x - s * 0.4, c.y + s * 0.56), Pos2::new(c.x - s * 0.72, c.y + s * 0.28)], stroke);
        }
        Icon::Play => {
            let pts = vec![
                Pos2::new(c.x - s * 0.45, c.y - s * 0.68),
                Pos2::new(c.x + s * 0.68, c.y),
                Pos2::new(c.x - s * 0.45, c.y + s * 0.68),
            ];
            painter.add(egui::Shape::convex_polygon(pts, color, Stroke::NONE));
        }
        Icon::Stop => {
            let r = Rect::from_center_size(c, Vec2::splat(s * 1.15));
            painter.rect_filled(r, CornerRadius::same(2), color);
        }
        Icon::Refresh => {
            let rad = s * 0.62;
            let pts: Vec<Pos2> = (0..18)
                .map(|i| {
                    let a = -0.3 + (i as f32 / 17.0) * std::f32::consts::PI * 1.6;
                    Pos2::new(c.x + rad * a.cos(), c.y + rad * a.sin())
                })
                .collect();
            painter.add(egui::Shape::line(pts, stroke));
            let tip = Pos2::new(c.x + rad * (-0.3_f32).cos(), c.y + rad * (-0.3_f32).sin());
            painter.line_segment([tip, Pos2::new(tip.x - s * 0.35, tip.y - s * 0.12)], stroke);
            painter.line_segment([tip, Pos2::new(tip.x + s * 0.08, tip.y - s * 0.38)], stroke);
        }
        Icon::Copy => {
            let back = Rect::from_min_size(Pos2::new(c.x - s * 0.68, c.y - s * 0.72), Vec2::new(s * 0.95, s * 1.1));
            let front = Rect::from_min_size(Pos2::new(c.x - s * 0.25, c.y - s * 0.32), Vec2::new(s * 0.95, s * 1.1));
            painter.rect_stroke(back, CornerRadius::same(2), stroke, egui::StrokeKind::Inside);
            painter.rect_filled(front, CornerRadius::same(2), theme::PANEL);
            painter.rect_stroke(front, CornerRadius::same(2), stroke, egui::StrokeKind::Inside);
        }
        Icon::OpenExt => {
            let b = Rect::from_min_size(Pos2::new(c.x - s * 0.72, c.y - s * 0.28), Vec2::splat(s * 1.05));
            painter.rect_stroke(b, CornerRadius::same(2), stroke, egui::StrokeKind::Inside);
            let tip = Pos2::new(c.x + s * 0.72, c.y - s * 0.72);
            painter.line_segment([Pos2::new(c.x - s * 0.05, c.y + s * 0.05), tip], stroke);
            painter.line_segment([tip, Pos2::new(tip.x - s * 0.45, tip.y)], stroke);
            painter.line_segment([tip, Pos2::new(tip.x, tip.y + s * 0.45)], stroke);
        }
        Icon::ExpandAll => {
            painter.line_segment([Pos2::new(c.x - s * 0.48, c.y - s * 0.1), Pos2::new(c.x, c.y - s * 0.55)], stroke);
            painter.line_segment([Pos2::new(c.x, c.y - s * 0.55), Pos2::new(c.x + s * 0.48, c.y - s * 0.1)], stroke);
            painter.line_segment([Pos2::new(c.x - s * 0.48, c.y + s * 0.15), Pos2::new(c.x, c.y + s * 0.6)], stroke);
            painter.line_segment([Pos2::new(c.x, c.y + s * 0.6), Pos2::new(c.x + s * 0.48, c.y + s * 0.15)], stroke);
        }
        Icon::CollapseAll => {
            painter.line_segment([Pos2::new(c.x - s * 0.48, c.y - s * 0.55), Pos2::new(c.x, c.y - s * 0.1)], stroke);
            painter.line_segment([Pos2::new(c.x, c.y - s * 0.1), Pos2::new(c.x + s * 0.48, c.y - s * 0.55)], stroke);
            painter.line_segment([Pos2::new(c.x - s * 0.48, c.y + s * 0.58), Pos2::new(c.x, c.y + s * 0.13)], stroke);
            painter.line_segment([Pos2::new(c.x, c.y + s * 0.13), Pos2::new(c.x + s * 0.48, c.y + s * 0.58)], stroke);
        }
        Icon::Search => {
            let center = Pos2::new(c.x - s * 0.16, c.y - s * 0.16);
            painter.circle_stroke(center, s * 0.48, stroke);
            painter.line_segment([Pos2::new(c.x + s * 0.18, c.y + s * 0.18), Pos2::new(c.x + s * 0.72, c.y + s * 0.72)], stroke);
        }
        Icon::SideBySide => {
            let l = Rect::from_min_max(Pos2::new(c.x - s * 0.78, c.y - s * 0.62), Pos2::new(c.x - s * 0.1, c.y + s * 0.62));
            let r = Rect::from_min_max(Pos2::new(c.x + s * 0.1, c.y - s * 0.62), Pos2::new(c.x + s * 0.78, c.y + s * 0.62));
            painter.rect_stroke(l, CornerRadius::same(1), stroke, egui::StrokeKind::Inside);
            painter.rect_stroke(r, CornerRadius::same(1), stroke, egui::StrokeKind::Inside);
        }
        Icon::Unified => {
            let r = Rect::from_center_size(c, Vec2::new(s * 1.45, s * 1.24));
            painter.rect_stroke(r, CornerRadius::same(1), stroke, egui::StrokeKind::Inside);
            painter.line_segment([Pos2::new(r.left() + s * 0.25, c.y - s * 0.22), Pos2::new(r.right() - s * 0.25, c.y - s * 0.22)], stroke);
            painter.line_segment([Pos2::new(r.left() + s * 0.25, c.y + s * 0.22), Pos2::new(r.right() - s * 0.25, c.y + s * 0.22)], stroke);
        }
        Icon::Hunk => {
            painter.line_segment([Pos2::new(c.x - s * 0.65, c.y - s * 0.48), Pos2::new(c.x + s * 0.65, c.y - s * 0.48)], stroke);
            painter.line_segment([Pos2::new(c.x - s * 0.42, c.y), Pos2::new(c.x + s * 0.42, c.y)], Stroke::new(stroke.width, theme::ACCENT));
            painter.line_segment([Pos2::new(c.x - s * 0.65, c.y + s * 0.48), Pos2::new(c.x + s * 0.65, c.y + s * 0.48)], stroke);
        }
        Icon::Hash => {
            painter.line_segment([Pos2::new(c.x - s * 0.28, c.y - s * 0.7), Pos2::new(c.x - s * 0.4, c.y + s * 0.7)], stroke);
            painter.line_segment([Pos2::new(c.x + s * 0.36, c.y - s * 0.7), Pos2::new(c.x + s * 0.24, c.y + s * 0.7)], stroke);
            painter.line_segment([Pos2::new(c.x - s * 0.68, c.y - s * 0.22), Pos2::new(c.x + s * 0.68, c.y - s * 0.22)], stroke);
            painter.line_segment([Pos2::new(c.x - s * 0.72, c.y + s * 0.26), Pos2::new(c.x + s * 0.64, c.y + s * 0.26)], stroke);
        }
        Icon::Ignore => {
            painter.circle_stroke(c, s * 0.62, stroke);
            painter.line_segment([Pos2::new(c.x - s * 0.46, c.y + s * 0.46), Pos2::new(c.x + s * 0.46, c.y - s * 0.46)], stroke);
        }
        Icon::Changed => {
            let pts = vec![
                Pos2::new(c.x, c.y - s * 0.68),
                Pos2::new(c.x + s * 0.72, c.y + s * 0.62),
                Pos2::new(c.x - s * 0.72, c.y + s * 0.62),
            ];
            painter.add(egui::Shape::closed_line(pts, stroke));
        }
        Icon::Modified => {
            painter.line_segment([Pos2::new(c.x - s * 0.58, c.y + s * 0.58), Pos2::new(c.x + s * 0.58, c.y - s * 0.58)], stroke);
            painter.line_segment([Pos2::new(c.x + s * 0.25, c.y - s * 0.68), Pos2::new(c.x + s * 0.68, c.y - s * 0.25)], stroke);
            painter.line_segment([Pos2::new(c.x - s * 0.68, c.y + s * 0.68), Pos2::new(c.x - s * 0.28, c.y + s * 0.68)], stroke);
        }
        Icon::Added => {
            painter.line_segment([Pos2::new(c.x, c.y - s * 0.62), Pos2::new(c.x, c.y + s * 0.62)], stroke);
            painter.line_segment([Pos2::new(c.x - s * 0.62, c.y), Pos2::new(c.x + s * 0.62, c.y)], stroke);
        }
        Icon::Removed => {
            painter.line_segment([Pos2::new(c.x - s * 0.62, c.y), Pos2::new(c.x + s * 0.62, c.y)], stroke);
        }
        Icon::Binary => {
            let pts = vec![
                Pos2::new(c.x, c.y - s * 0.70),
                Pos2::new(c.x + s * 0.70, c.y),
                Pos2::new(c.x, c.y + s * 0.70),
                Pos2::new(c.x - s * 0.70, c.y),
            ];
            painter.add(egui::Shape::closed_line(pts, stroke));
            painter.circle_filled(c, s * 0.20, color);
        }
        Icon::Code => {
            painter.line_segment([Pos2::new(c.x - s * 0.42, c.y - s * 0.42), Pos2::new(c.x - s * 0.80, c.y)], stroke);
            painter.line_segment([Pos2::new(c.x - s * 0.80, c.y), Pos2::new(c.x - s * 0.42, c.y + s * 0.42)], stroke);
            painter.line_segment([Pos2::new(c.x + s * 0.42, c.y - s * 0.42), Pos2::new(c.x + s * 0.80, c.y)], stroke);
            painter.line_segment([Pos2::new(c.x + s * 0.80, c.y), Pos2::new(c.x + s * 0.42, c.y + s * 0.42)], stroke);
            painter.line_segment([Pos2::new(c.x + s * 0.14, c.y - s * 0.56), Pos2::new(c.x - s * 0.14, c.y + s * 0.56)], stroke);
        }
        Icon::Eol => {
            painter.line_segment([Pos2::new(c.x + s * 0.55, c.y - s * 0.52), Pos2::new(c.x + s * 0.55, c.y + s * 0.22)], stroke);
            painter.line_segment([Pos2::new(c.x + s * 0.55, c.y + s * 0.22), Pos2::new(c.x - s * 0.58, c.y + s * 0.22)], stroke);
            painter.line_segment([Pos2::new(c.x - s * 0.22, c.y - s * 0.14), Pos2::new(c.x - s * 0.58, c.y + s * 0.22)], stroke);
            painter.line_segment([Pos2::new(c.x - s * 0.22, c.y + s * 0.58), Pos2::new(c.x - s * 0.58, c.y + s * 0.22)], stroke);
        }
        Icon::All => {
            painter.line_segment([Pos2::new(c.x - s * 0.65, c.y - s * 0.44), Pos2::new(c.x + s * 0.65, c.y - s * 0.44)], stroke);
            painter.line_segment([Pos2::new(c.x - s * 0.65, c.y), Pos2::new(c.x + s * 0.65, c.y)], stroke);
            painter.line_segment([Pos2::new(c.x - s * 0.65, c.y + s * 0.44), Pos2::new(c.x + s * 0.65, c.y + s * 0.44)], stroke);
        }
        Icon::Edit => {
            let tip = Pos2::new(c.x - s * 0.68, c.y + s * 0.68);
            let p1 = Pos2::new(c.x - s * 0.25, c.y + s * 0.62);
            let p2 = Pos2::new(c.x + s * 0.66, c.y - s * 0.29);
            let p3 = Pos2::new(c.x + s * 0.29, c.y - s * 0.66);
            let p4 = Pos2::new(c.x - s * 0.62, c.y + s * 0.25);
            painter.add(egui::Shape::closed_line(vec![tip, p1, p2, p3, p4], stroke));
            painter.line_segment([p1, p4], stroke);
        }
        Icon::Check => {
            paint_check(painter, rect, color);
        }
        Icon::EyeOff => {
            let l = Pos2::new(c.x - s * 0.78, c.y);
            let r = Pos2::new(c.x + s * 0.78, c.y);
            let t = Pos2::new(c.x, c.y - s * 0.50);
            let b = Pos2::new(c.x, c.y + s * 0.50);
            painter.add(egui::Shape::closed_line(vec![l, t, r, b], stroke));
            painter.circle_stroke(c, s * 0.22, stroke);
            painter.line_segment([Pos2::new(c.x - s * 0.68, c.y + s * 0.62), Pos2::new(c.x + s * 0.68, c.y - s * 0.62)], stroke);
        }
        Icon::Project => {
            let pts = vec![
                Pos2::new(c.x, c.y - s * 0.74),
                Pos2::new(c.x + s * 0.70, c.y - s * 0.34),
                Pos2::new(c.x + s * 0.70, c.y + s * 0.34),
                Pos2::new(c.x, c.y + s * 0.74),
                Pos2::new(c.x - s * 0.70, c.y + s * 0.34),
                Pos2::new(c.x - s * 0.70, c.y - s * 0.34),
            ];
            painter.add(egui::Shape::closed_line(pts, stroke));
            painter.line_segment([Pos2::new(c.x, c.y), Pos2::new(c.x, c.y + s * 0.74)], stroke);
            painter.line_segment([Pos2::new(c.x, c.y), Pos2::new(c.x - s * 0.70, c.y - s * 0.34)], stroke);
            painter.line_segment([Pos2::new(c.x, c.y), Pos2::new(c.x + s * 0.70, c.y - s * 0.34)], stroke);
        }
        Icon::Engine => {
            let rad = s * 0.46;
            painter.circle_stroke(c, rad, stroke);
            painter.circle_filled(c, s * 0.16, color);
            for (dx, dy) in [(0.0, -1.0), (0.0, 1.0), (-1.0, 0.0), (1.0, 0.0)] {
                painter.line_segment(
                    [
                        Pos2::new(c.x + dx * rad, c.y + dy * rad),
                        Pos2::new(c.x + dx * s * 0.80, c.y + dy * s * 0.80),
                    ],
                    stroke,
                );
            }
        }
        Icon::Depot => {
            let top = Rect::from_center_size(Pos2::new(c.x, c.y - s * 0.42), Vec2::new(s * 1.35, s * 0.42));
            let mid = Rect::from_center_size(c, Vec2::new(s * 1.35, s * 0.42));
            let bot = Rect::from_center_size(Pos2::new(c.x, c.y + s * 0.42), Vec2::new(s * 1.35, s * 0.42));
            for rr in [top, mid, bot] {
                painter.rect_stroke(rr, CornerRadius::same(2), stroke, egui::StrokeKind::Inside);
            }
        }
        Icon::Team => {
            painter.circle_stroke(Pos2::new(c.x - s * 0.25, c.y - s * 0.30), s * 0.24, stroke);
            painter.circle_stroke(Pos2::new(c.x + s * 0.32, c.y - s * 0.22), s * 0.18, stroke);
            painter.line_segment([Pos2::new(c.x - s * 0.72, c.y + s * 0.56), Pos2::new(c.x + s * 0.22, c.y + s * 0.56)], stroke);
            painter.line_segment([Pos2::new(c.x - s * 0.72, c.y + s * 0.56), Pos2::new(c.x - s * 0.48, c.y + s * 0.12)], stroke);
            painter.line_segment([Pos2::new(c.x + s * 0.22, c.y + s * 0.56), Pos2::new(c.x - s * 0.02, c.y + s * 0.12)], stroke);
            painter.line_segment([Pos2::new(c.x + s * 0.26, c.y + s * 0.52), Pos2::new(c.x + s * 0.72, c.y + s * 0.52)], stroke);
        }
        Icon::History => {
            painter.circle_stroke(c, s * 0.68, stroke);
            painter.line_segment([c, Pos2::new(c.x, c.y - s * 0.38)], stroke);
            painter.line_segment([c, Pos2::new(c.x + s * 0.32, c.y + s * 0.18)], stroke);
        }
        Icon::Info => {
            painter.circle_stroke(c, s * 0.68, stroke);
            painter.circle_filled(Pos2::new(c.x, c.y - s * 0.32), s * 0.11, color);
            painter.line_segment([Pos2::new(c.x, c.y - s * 0.08), Pos2::new(c.x, c.y + s * 0.42)], stroke);
        }
        Icon::Prev => {
            painter.line_segment([Pos2::new(c.x + s * 0.25, c.y - s * 0.50), Pos2::new(c.x - s * 0.30, c.y)], stroke);
            painter.line_segment([Pos2::new(c.x - s * 0.30, c.y), Pos2::new(c.x + s * 0.25, c.y + s * 0.50)], stroke);
        }
        Icon::Next => {
            painter.line_segment([Pos2::new(c.x - s * 0.25, c.y - s * 0.50), Pos2::new(c.x + s * 0.30, c.y)], stroke);
            painter.line_segment([Pos2::new(c.x + s * 0.30, c.y), Pos2::new(c.x - s * 0.25, c.y + s * 0.50)], stroke);
        }
        Icon::Up => {
            painter.line_segment([Pos2::new(c.x - s * 0.48, c.y + s * 0.22), Pos2::new(c.x, c.y - s * 0.28)], stroke);
            painter.line_segment([Pos2::new(c.x, c.y - s * 0.28), Pos2::new(c.x + s * 0.48, c.y + s * 0.22)], stroke);
        }
        Icon::Down => {
            painter.line_segment([Pos2::new(c.x - s * 0.48, c.y - s * 0.22), Pos2::new(c.x, c.y + s * 0.28)], stroke);
            painter.line_segment([Pos2::new(c.x, c.y + s * 0.28), Pos2::new(c.x + s * 0.48, c.y - s * 0.22)], stroke);
        }
        Icon::ZoomIn => {
            painter.line_segment([Pos2::new(c.x - s * 0.55, c.y), Pos2::new(c.x + s * 0.55, c.y)], stroke);
            painter.line_segment([Pos2::new(c.x, c.y - s * 0.55), Pos2::new(c.x, c.y + s * 0.55)], stroke);
        }
        Icon::ZoomOut => {
            painter.line_segment([Pos2::new(c.x - s * 0.55, c.y), Pos2::new(c.x + s * 0.55, c.y)], stroke);
        }
        Icon::Settings => {
            let rad = s * 0.50;
            painter.circle_stroke(c, rad, stroke);
            painter.circle_stroke(c, s * 0.20, stroke);
            for i in 0..8 {
                let a = (i as f32) * std::f32::consts::FRAC_PI_4;
                let dx = a.cos();
                let dy = a.sin();
                painter.line_segment(
                    [
                        Pos2::new(c.x + dx * rad, c.y + dy * rad),
                        Pos2::new(c.x + dx * s * 0.82, c.y + dy * s * 0.82),
                    ],
                    stroke,
                );
            }
        }
        Icon::Size => {
            painter.line_segment([Pos2::new(c.x - s * 0.72, c.y + s * 0.62), Pos2::new(c.x + s * 0.72, c.y + s * 0.62)], stroke);
            let bw = s * 0.30;
            painter.rect_filled(Rect::from_min_max(Pos2::new(c.x - s * 0.60, c.y + s * 0.14), Pos2::new(c.x - s * 0.60 + bw, c.y + s * 0.52)), CornerRadius::same(1), color);
            painter.rect_filled(Rect::from_min_max(Pos2::new(c.x - bw * 0.5, c.y - s * 0.22), Pos2::new(c.x + bw * 0.5, c.y + s * 0.52)), CornerRadius::same(1), color);
            painter.rect_filled(Rect::from_min_max(Pos2::new(c.x + s * 0.60 - bw, c.y - s * 0.62), Pos2::new(c.x + s * 0.60, c.y + s * 0.52)), CornerRadius::same(1), color);
        }
        Icon::SortSize => {
            painter.line_segment([Pos2::new(c.x - s * 0.75, c.y - s * 0.44), Pos2::new(c.x + s * 0.05, c.y - s * 0.44)], stroke);
            painter.line_segment([Pos2::new(c.x - s * 0.75, c.y), Pos2::new(c.x - s * 0.15, c.y)], stroke);
            painter.line_segment([Pos2::new(c.x - s * 0.75, c.y + s * 0.44), Pos2::new(c.x - s * 0.35, c.y + s * 0.44)], stroke);
            painter.line_segment([Pos2::new(c.x + s * 0.45, c.y - s * 0.52), Pos2::new(c.x + s * 0.45, c.y + s * 0.52)], stroke);
            painter.line_segment([Pos2::new(c.x + s * 0.18, c.y + s * 0.24), Pos2::new(c.x + s * 0.45, c.y + s * 0.54)], stroke);
            painter.line_segment([Pos2::new(c.x + s * 0.72, c.y + s * 0.24), Pos2::new(c.x + s * 0.45, c.y + s * 0.54)], stroke);
        }
        Icon::Storage => {
            let r = Rect::from_center_size(c, Vec2::new(s * 1.48, s * 1.12));
            painter.rect_stroke(r, CornerRadius::same(3), stroke, egui::StrokeKind::Inside);
            painter.line_segment([Pos2::new(r.left() + s * 0.18, c.y + s * 0.16), Pos2::new(r.right() - s * 0.18, c.y + s * 0.16)], stroke);
            painter.circle_filled(Pos2::new(r.right() - s * 0.28, r.bottom() - s * 0.22), s * 0.11, color);
        }
        Icon::Lock => {
            let body = Rect::from_center_size(Pos2::new(c.x, c.y + s * 0.22), Vec2::new(s * 1.16, s * 0.88));
            painter.rect_stroke(body, CornerRadius::same(2), stroke, egui::StrokeKind::Inside);
            let shackle_w = s * 0.34;
            painter.line_segment([Pos2::new(c.x - shackle_w, body.top()), Pos2::new(c.x - shackle_w, c.y - s * 0.42)], stroke);
            painter.line_segment([Pos2::new(c.x + shackle_w, body.top()), Pos2::new(c.x + shackle_w, c.y - s * 0.42)], stroke);
            painter.line_segment([Pos2::new(c.x - shackle_w, c.y - s * 0.42), Pos2::new(c.x - shackle_w * 0.45, c.y - s * 0.72)], stroke);
            painter.line_segment([Pos2::new(c.x + shackle_w, c.y - s * 0.42), Pos2::new(c.x + shackle_w * 0.45, c.y - s * 0.72)], stroke);
            painter.line_segment([Pos2::new(c.x - shackle_w * 0.45, c.y - s * 0.72), Pos2::new(c.x + shackle_w * 0.45, c.y - s * 0.72)], stroke);
            painter.circle_filled(Pos2::new(c.x, body.center().y), s * 0.12, color);
        }
        Icon::Unlock => {
            let body = Rect::from_center_size(Pos2::new(c.x, c.y + s * 0.24), Vec2::new(s * 1.16, s * 0.88));
            painter.rect_stroke(body, CornerRadius::same(2), stroke, egui::StrokeKind::Inside);
            let shackle_w = s * 0.34;
            painter.line_segment([Pos2::new(c.x - shackle_w, body.top()), Pos2::new(c.x - shackle_w, c.y - s * 0.46)], stroke);
            painter.line_segment([Pos2::new(c.x - shackle_w, c.y - s * 0.46), Pos2::new(c.x - shackle_w * 0.35, c.y - s * 0.76)], stroke);
            painter.line_segment([Pos2::new(c.x - shackle_w * 0.35, c.y - s * 0.76), Pos2::new(c.x + shackle_w * 0.45, c.y - s * 0.76)], stroke);
            painter.line_segment([Pos2::new(c.x + shackle_w * 0.45, c.y - s * 0.76), Pos2::new(c.x + shackle_w, c.y - s * 0.46)], stroke);
            painter.circle_filled(Pos2::new(c.x, body.center().y), s * 0.12, color);
        }
        Icon::Upload => {
            painter.line_segment([Pos2::new(c.x, c.y + s * 0.36), Pos2::new(c.x, c.y - s * 0.62)], stroke);
            painter.line_segment([Pos2::new(c.x - s * 0.42, c.y - s * 0.22), Pos2::new(c.x, c.y - s * 0.64)], stroke);
            painter.line_segment([Pos2::new(c.x + s * 0.42, c.y - s * 0.22), Pos2::new(c.x, c.y - s * 0.64)], stroke);
            painter.line_segment([Pos2::new(c.x - s * 0.68, c.y + s * 0.62), Pos2::new(c.x + s * 0.68, c.y + s * 0.62)], stroke);
        }
        Icon::Undo => {
            painter.line_segment([Pos2::new(c.x - s * 0.64, c.y - s * 0.12), Pos2::new(c.x + s * 0.28, c.y - s * 0.12)], stroke);
            painter.line_segment([Pos2::new(c.x + s * 0.28, c.y - s * 0.12), Pos2::new(c.x + s * 0.62, c.y + s * 0.18)], stroke);
            painter.line_segment([Pos2::new(c.x + s * 0.62, c.y + s * 0.18), Pos2::new(c.x + s * 0.28, c.y + s * 0.56)], stroke);
            painter.line_segment([Pos2::new(c.x - s * 0.24, c.y - s * 0.50), Pos2::new(c.x - s * 0.66, c.y - s * 0.12)], stroke);
            painter.line_segment([Pos2::new(c.x - s * 0.24, c.y + s * 0.26), Pos2::new(c.x - s * 0.66, c.y - s * 0.12)], stroke);
        }
        Icon::More => {
            let r = (s * 0.18).max(1.5);
            painter.circle_filled(Pos2::new(c.x - s * 0.55, c.y), r, color);
            painter.circle_filled(Pos2::new(c.x, c.y), r, color);
            painter.circle_filled(Pos2::new(c.x + s * 0.55, c.y), r, color);
        }
        Icon::Plus => {
            painter.line_segment([Pos2::new(c.x - s * 0.58, c.y), Pos2::new(c.x + s * 0.58, c.y)], stroke);
            painter.line_segment([Pos2::new(c.x, c.y - s * 0.58), Pos2::new(c.x, c.y + s * 0.58)], stroke);
        }
        Icon::Terminal => {
            let r = Rect::from_center_size(c, Vec2::new(s * 1.56, s * 1.24));
            painter.rect_stroke(r, CornerRadius::same(2), stroke, egui::StrokeKind::Inside);
            painter.line_segment([Pos2::new(r.left() + s * 0.28, c.y - s * 0.26), Pos2::new(r.left() + s * 0.62, c.y)], stroke);
            painter.line_segment([Pos2::new(r.left() + s * 0.28, c.y + s * 0.26), Pos2::new(r.left() + s * 0.62, c.y)], stroke);
            painter.line_segment([Pos2::new(r.left() + s * 0.78, c.y + s * 0.26), Pos2::new(r.right() - s * 0.28, c.y + s * 0.26)], stroke);
        }
    }
}

/// Crisp icon-only button with hover background, active highlight, and tooltip.
pub fn button(
    ui: &mut egui::Ui,
    icon: Icon,
    size: Vec2,
    active: bool,
    primary: bool,
    tooltip: &str,
) -> Response {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let (bg, border, fg) = if primary {
        (
            if resp.hovered() {
                Color32::from_rgb(0xc4, 0xdf, 0xff)
            } else {
                theme::ACCENT
            },
            theme::ACCENT,
            theme::ACCENT_TEXT,
        )
    } else if active {
        (theme::NAV_ACTIVE_BG, theme::ACCENT, theme::ACCENT)
    } else if resp.hovered() {
        (theme::BTN_HOVER, theme::NAV_ACTIVE_BORDER, theme::TEXT)
    } else {
        (theme::BTN, theme::BORDER, theme::MUTED)
    };

    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(7), bg);
    p.rect_stroke(rect, CornerRadius::same(7), Stroke::new(1.0_f32, border), egui::StrokeKind::Inside);

    let icon_rect = Rect::from_center_size(rect.center(), Vec2::splat(size.x.min(size.y) * 0.56));
    paint(p, icon_rect, icon, fg);

    resp.on_hover_text(tooltip)
}

/// Sidebar navigation icon button with active left indicator pill.
pub fn nav_button(
    ui: &mut egui::Ui,
    icon: Icon,
    active: bool,
    tooltip: &str,
) -> Response {
    let size = Vec2::new(40.0, 40.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let bg = if active {
        theme::NAV_ACTIVE_BG
    } else if resp.hovered() {
        theme::BTN_HOVER
    } else {
        Color32::TRANSPARENT
    };
    let fg = if active {
        theme::ACCENT
    } else if resp.hovered() {
        theme::TEXT
    } else {
        theme::MUTED
    };

    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(8), bg);
    if active {
        p.rect_stroke(
            rect,
            CornerRadius::same(8),
            Stroke::new(1.0_f32, theme::NAV_ACTIVE_BORDER),
            egui::StrokeKind::Inside,
        );
        let bar = Rect::from_min_size(
            Pos2::new(rect.left() - 6.0, rect.top() + 8.0),
            Vec2::new(3.0, rect.height() - 16.0),
        );
        p.rect_filled(bar, CornerRadius::same(2), theme::ACCENT);
    }

    let icon_rect = Rect::from_center_size(rect.center(), Vec2::splat(20.0));
    paint(p, icon_rect, icon, fg);

    resp.on_hover_text(tooltip)
}

/// Crisp vector checkmark (zero Unicode tofu).
pub fn paint_check(painter: &egui::Painter, rect: Rect, color: Color32) {
    let s = Stroke::new(1.7_f32, color);
    let p1 = Pos2::new(rect.left() + rect.width() * 0.18, rect.top() + rect.height() * 0.54);
    let p2 = Pos2::new(rect.left() + rect.width() * 0.42, rect.top() + rect.height() * 0.78);
    let p3 = Pos2::new(rect.left() + rect.width() * 0.84, rect.top() + rect.height() * 0.24);
    painter.line_segment([p1, p2], s);
    painter.line_segment([p2, p3], s);
}

/// Crisp vector disclosure chevron (zero Unicode tofu).
pub fn paint_chevron(painter: &egui::Painter, rect: Rect, expanded: bool, color: Color32) {
    let s = Stroke::new(1.4_f32, color);
    let cx = rect.center().x;
    let cy = rect.center().y;
    let r = rect.width().min(rect.height()) * 0.28;
    if expanded {
        painter.line_segment([Pos2::new(cx - r, cy - r * 0.45), Pos2::new(cx, cy + r * 0.55)], s);
        painter.line_segment([Pos2::new(cx, cy + r * 0.55), Pos2::new(cx + r, cy - r * 0.45)], s);
    } else {
        painter.line_segment([Pos2::new(cx - r * 0.45, cy - r), Pos2::new(cx + r * 0.55, cy)], s);
        painter.line_segment([Pos2::new(cx + r * 0.55, cy), Pos2::new(cx - r * 0.45, cy + r)], s);
    }
}