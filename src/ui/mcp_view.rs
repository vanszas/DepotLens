use eframe::egui::{self, RichText, ScrollArea, Vec2};

use crate::app::VersioningApp;
use crate::mcp::TOOL_LIST;
use crate::theme;
use crate::ui::icons::{self, Icon};

pub fn show(_app: &mut VersioningApp, ui: &mut egui::Ui) {
    let exe_path = std::env::current_exe()
        .map(|p| p.to_string_lossy().replace('\\', "\\\\"))
        .unwrap_or_else(|_| "D:\\\\Versioning\\\\target\\\\release\\\\versioning.exe".into());

    let snippet = format!(
        "{{\n  \"mcpServers\": {{\n    \"versioning\": {{\n      \"command\": \"{exe_path}\",\n      \"args\": [\"--mcp\"]\n    }}\n  }}\n}}"
    );

    ScrollArea::vertical()
        .id_salt("mcp_page_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            theme::next_step_frame().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    theme::icon_tile(ui, 40.0, Icon::Mcp, theme::ACCENT);
                    ui.add_space(4.0);
                    ui.label(RichText::new("mcp_config.json").size(14.5).strong());
                    theme::badge(ui, "STDIO", theme::ADDED, theme::ADDED_BG);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if icons::button(ui, Icon::Copy, Vec2::splat(32.0), false, true, "Copy JSON")
                            .clicked()
                        {
                            ui.ctx().copy_text(snippet.clone());
                        }
                    });
                });
                ui.add_space(8.0);
                theme::subpanel_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ScrollArea::horizontal().id_salt("mcp_cfg_h").show(ui, |ui| {
                        ui.label(RichText::new(&snippet).monospace().size(12.0).color(theme::ACCENT));
                    });
                });
            });

            ui.add_space(8.0);

            theme::panel_frame().show(ui, |ui| {
                ui.set_width(ui.available_width());
                theme::badge(ui, &format!("{} TOOLS", TOOL_LIST.len()), theme::TEXT, theme::BTN);
                ui.add_space(6.0);
                for t in TOOL_LIST {
                    ui.horizontal(|ui| {
                        theme::badge(ui, "MCP", theme::ACCENT, theme::MODIFIED_BG);
                        ui.add(
                            egui::Label::new(RichText::new(t.name).monospace().size(12.0))
                                .truncate(),
                        )
                        .on_hover_text(t.description);
                    });
                    ui.add_space(2.0);
                }
            });
        });
}
