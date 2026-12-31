use eframe::egui::{self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, Margin, Stroke, Vec2};
use std::sync::Arc;

// Pure Obsidian Monochrome palette (zero blue tint, semantic diff/status colors only)
pub const BG: Color32 = Color32::from_rgb(8, 8, 10);
pub const SIDEBAR: Color32 = Color32::from_rgb(12, 12, 15);
pub const PANEL: Color32 = Color32::from_rgb(17, 17, 21);
pub const INPUT_BG: Color32 = Color32::from_rgb(14, 14, 18);
pub const BORDER: Color32 = Color32::from_rgb(30, 30, 36);
pub const BTN: Color32 = Color32::from_rgb(22, 22, 27);
pub const BTN_HOVER: Color32 = Color32::from_rgb(31, 31, 38);
pub const TILE_BG: Color32 = Color32::from_rgb(22, 22, 27);
pub const TEXT: Color32 = Color32::from_rgb(244, 244, 245);
pub const MUTED: Color32 = Color32::from_rgb(138, 138, 148);
pub const ACCENT: Color32 = Color32::from_rgb(250, 250, 250);
pub const ACCENT_TEXT: Color32 = Color32::from_rgb(9, 9, 11);
pub const NAV_ACTIVE_BG: Color32 = Color32::from_rgb(24, 24, 29);
pub const NAV_ACTIVE_BORDER: Color32 = Color32::from_rgb(56, 56, 66);
pub const NEXT_BG: Color32 = Color32::from_rgb(15, 15, 19);
pub const NEXT_BORDER: Color32 = Color32::from_rgb(38, 38, 46);

pub const ERROR: Color32 = Color32::from_rgb(248, 113, 113);
pub const ERROR_BG: Color32 = Color32::from_rgb(38, 18, 20);
pub const ADDED: Color32 = Color32::from_rgb(52, 211, 153);
pub const ADDED_BG: Color32 = Color32::from_rgb(14, 34, 26);
pub const MODIFIED: Color32 = Color32::from_rgb(251, 191, 36);
pub const MODIFIED_BG: Color32 = Color32::from_rgb(36, 29, 14);
pub const WARN: Color32 = Color32::from_rgb(251, 191, 36);
pub const WARN_BG: Color32 = Color32::from_rgb(36, 29, 14);

fn load_system_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();

    if let Ok(bytes) = std::fs::read(r"C:\Windows\Fonts\segoeui.ttf") {
        fonts.font_data.insert(
            "segoe_ui".into(),
            Arc::new(FontData::from_owned(bytes)),
        );
        if let Some(fam) = fonts.families.get_mut(&FontFamily::Proportional) {
            fam.insert(0, "segoe_ui".into());
        }
    }

    fonts.font_data.insert(
        "poppins".into(),
        Arc::new(FontData::from_static(include_bytes!(
            "../assets/fonts/Poppins-Regular.ttf"
        ))),
    );
    if let Some(fam) = fonts.families.get_mut(&FontFamily::Proportional) {
        fam.insert(0, "poppins".into());
    }

    if let Ok(bytes) = std::fs::read(r"C:\Windows\Fonts\consola.ttf") {
        fonts.font_data.insert(
            "consolas".into(),
            Arc::new(FontData::from_owned(bytes)),
        );
        if let Some(fam) = fonts.families.get_mut(&FontFamily::Monospace) {
            fam.insert(0, "consolas".into());
        }
    }

    ctx.set_fonts(fonts);
}

pub fn apply_theme(ctx: &egui::Context) {
    load_system_fonts(ctx);

    let mut visuals = egui::Visuals::dark();
    visuals.dark_mode = true;
    visuals.override_text_color = Some(TEXT);
    visuals.panel_fill = BG;
    visuals.window_fill = PANEL;
    visuals.extreme_bg_color = INPUT_BG;
    visuals.faint_bg_color = Color32::from_rgb(18, 18, 22);
    visuals.code_bg_color = INPUT_BG;
    visuals.warn_fg_color = WARN;
    visuals.error_fg_color = ERROR;
    visuals.hyperlink_color = ACCENT;
    visuals.selection.bg_fill = NAV_ACTIVE_BG;
    visuals.selection.stroke = Stroke::new(1.0_f32, ACCENT);
    visuals.window_stroke = Stroke::new(1.0_f32, BORDER);
    visuals.window_corner_radius = CornerRadius::same(10);
    visuals.menu_corner_radius = CornerRadius::same(8);

    visuals.widgets.noninteractive.bg_fill = PANEL;
    visuals.widgets.noninteractive.weak_bg_fill = PANEL;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, MUTED);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(6);

    visuals.widgets.inactive.bg_fill = BTN;
    visuals.widgets.inactive.weak_bg_fill = BTN;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(6);

    visuals.widgets.hovered.bg_fill = BTN_HOVER;
    visuals.widgets.hovered.weak_bg_fill = BTN_HOVER;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, NAV_ACTIVE_BORDER);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, TEXT);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(6);

    visuals.widgets.active.bg_fill = NAV_ACTIVE_BG;
    visuals.widgets.active.weak_bg_fill = NAV_ACTIVE_BG;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, ACCENT);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, ACCENT);
    visuals.widgets.active.corner_radius = CornerRadius::same(6);

    visuals.widgets.open.bg_fill = BTN_HOVER;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0_f32, ACCENT);
    visuals.widgets.open.fg_stroke = Stroke::new(1.0_f32, TEXT);

    ctx.set_visuals(visuals);

    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = Vec2::new(6.0, 6.0);
    style.spacing.button_padding = Vec2::new(10.0, 5.0);
    style.spacing.indent = 12.0;
    style.spacing.window_margin = Margin::same(10);
    style.spacing.scroll.bar_width = 6.0;
    style.spacing.scroll.bar_inner_margin = 2.0;
    ctx.set_style(style);
}

pub fn panel_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(PANEL)
        .stroke(Stroke::new(1.0_f32, BORDER))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::symmetric(10, 8))
}

pub fn subpanel_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(PANEL)
        .stroke(Stroke::new(1.0_f32, BORDER))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::same(8))
}

pub fn next_step_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(NEXT_BG)
        .stroke(Stroke::new(1.0_f32, NEXT_BORDER))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(16, 12))
}

pub fn badge(ui: &mut egui::Ui, text: &str, fg: Color32, bg: Color32) {
    egui::Frame::new()
        .fill(bg)
        .corner_radius(CornerRadius::same(5))
        .inner_margin(Margin::symmetric(8, 3))
        .show(ui, |ui| {
            ui.label(egui::RichText::new(text).size(11.0).color(fg).strong());
        });
}

/// Rounded 40x40 monochrome icon tile.
pub fn icon_tile(ui: &mut egui::Ui, size: f32, icon: crate::ui::icons::Icon, fg: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::hover());
    ui.painter()
        .rect_filled(rect, CornerRadius::same(8), TILE_BG);
    crate::ui::icons::paint(ui.painter(), rect.shrink(size * 0.26), icon, fg);
}
