pub mod compare_view;
pub mod icons;
pub mod mcp_view;
pub mod overview_view;
pub mod p4_view;
pub mod settings_view;
pub mod workspace_shell;

use eframe::egui::{self, Color32, RichText, ScrollArea};

use crate::theme;

/// Render a unified/patch diff string with color-coded lines.
pub fn render_patch_text(ui: &mut egui::Ui, id_salt: &str, text: &str) {
    ScrollArea::both()
        .id_salt(id_salt)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            for line in text.lines() {
                let (fg, bg) = if line.starts_with('+') && !line.starts_with("+++") {
                    (theme::ADDED, theme::ADDED_BG)
                } else if line.starts_with('-') && !line.starts_with("---") {
                    (theme::ERROR, theme::ERROR_BG)
                } else if line.starts_with("@@") {
                    (theme::ACCENT, theme::MODIFIED_BG)
                } else if line.starts_with("diff ")
                    || line.starts_with("index ")
                    || line.starts_with("---")
                    || line.starts_with("+++")
                {
                    (theme::MUTED, Color32::TRANSPARENT)
                } else {
                    (theme::TEXT, Color32::TRANSPARENT)
                };

                egui::Frame::new()
                    .fill(bg)
                    .inner_margin(egui::Margin::symmetric(6, 1))
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.add(
                            egui::Label::new(
                                RichText::new(line)
                                    .monospace()
                                    .size(12.0)
                                    .color(fg),
                            )
                            .wrap_mode(egui::TextWrapMode::Extend),
                        );
                    });
            }
        });
}
