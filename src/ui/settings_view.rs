use eframe::egui::{self, Color32, RichText, ScrollArea, Vec2};
use std::process::Command;

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

use crate::app::{KeyBindings, SettingsTab, VersioningApp};
use crate::theme;

pub fn show(app: &mut VersioningApp, ui: &mut egui::Ui) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        for (tab, label) in [
            (SettingsTab::Updates, "Updates"),
            (SettingsTab::Shortcuts, "Shortcuts"),
            (SettingsTab::Changelog, "Changelog"),
        ] {
            let active = app.settings_tab == tab;
            if ui
                .add(
                    egui::Button::new(
                        RichText::new(label)
                            .size(12.0)
                            .strong()
                            .color(if active { theme::ACCENT } else { theme::MUTED }),
                    )
                    .fill(if active { theme::NAV_ACTIVE_BG } else { theme::PANEL })
                    .stroke(egui::Stroke::new(
                        1.0_f32,
                        if active { theme::ACCENT } else { theme::BORDER },
                    ))
                    .corner_radius(egui::CornerRadius::same(6))
                    .min_size(Vec2::new(92.0, 28.0)),
                )
                .clicked()
            {
                app.settings_tab = tab;
            }
        }
    });

    ui.add_space(10.0);
    ui.separator();
    ui.add_space(10.0);

    match app.settings_tab {
        SettingsTab::Updates => show_updates(app, ui),
        SettingsTab::Shortcuts => show_shortcuts(app, ui),
        SettingsTab::Changelog => show_changelog(ui),
    }
}

fn show_updates(app: &mut VersioningApp, ui: &mut egui::Ui) {
    let mut trigger_check = false;
    let mut save_repo = false;
    let mut open_url: Option<String> = None;
    let mut install_url: Option<String> = None;

    egui::Frame::new()
        .fill(theme::PANEL)
        .stroke(egui::Stroke::new(1.0_f32, theme::BORDER))
        .corner_radius(egui::CornerRadius::same(8))
        .inner_margin(egui::Margin::symmetric(16, 14))
        .show(ui, |ui| {
            ui.set_max_width(680.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Versioning").strong().size(15.0).color(theme::TEXT));
                theme::badge(
                    ui,
                    &format!("v{}", env!("CARGO_PKG_VERSION")),
                    theme::ACCENT,
                    theme::MODIFIED_BG,
                );
            });
            ui.add_space(8.0);
            ui.label(
                RichText::new("GitHub Repository (owner/repo)")
                    .size(11.5)
                    .color(theme::MUTED),
            );
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let resp = ui.add_sized(
                    Vec2::new(340.0, 26.0),
                    egui::TextEdit::singleline(&mut app.github_repo)
                        .hint_text("e.g. my-org/versioning"),
                );
                if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    save_repo = true;
                    trigger_check = true;
                }
                if ui.button("Save").clicked() {
                    save_repo = true;
                }
                let btn = ui.add_enabled(
                    !app.update_check_busy,
                    egui::Button::new(
                        RichText::new(if app.update_check_busy {
                            "Checking..."
                        } else {
                            "Check for Updates"
                        })
                        .size(11.5)
                        .strong()
                        .color(theme::BG),
                    )
                    .fill(theme::ACCENT)
                    .corner_radius(egui::CornerRadius::same(5))
                    .min_size(Vec2::new(130.0, 26.0)),
                );
                if btn.clicked() {
                    save_repo = true;
                    trigger_check = true;
                }
                if app.update_check_busy {
                    ui.add(egui::Spinner::new().color(theme::ACCENT));
                }
            });

            if let Some(ref res) = app.update_check_result {
                ui.add_space(12.0);
                ui.separator();
                ui.add_space(10.0);
                match res {
                    Ok(info) => {
                        ui.horizontal(|ui| {
                            if info.is_newer {
                                theme::badge(
                                    ui,
                                    "Update available",
                                    theme::WARN,
                                    Color32::from_rgba_unmultiplied(251, 191, 36, 36),
                                );
                            } else {
                                theme::badge(ui, "Up to date", theme::ADDED, theme::ADDED_BG);
                            }
                            ui.label(
                                RichText::new(&info.latest_tag)
                                    .monospace()
                                    .strong()
                                    .size(12.5)
                                    .color(theme::TEXT),
                            );
                            if !info.published_at.is_empty() {
                                ui.label(
                                    RichText::new(&info.published_at)
                                        .size(11.0)
                                        .color(theme::MUTED),
                                );
                            }
                            if info.is_newer && !info.download_url.is_empty()
                                && ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new("Update & Restart")
                                                .size(11.0)
                                                .strong()
                                                .color(theme::BG),
                                        )
                                        .fill(theme::WARN)
                                        .corner_radius(egui::CornerRadius::same(5)),
                                    )
                                    .clicked()
                            {
                                install_url = Some(info.download_url.clone());
                            }
                            if !info.html_url.is_empty()
                                && ui.button("Open Release Page").clicked()
                            {
                                open_url = Some(info.html_url.clone());
                            }
                        });
                        if !info.body.trim().is_empty() {
                            ui.add_space(8.0);
                            ScrollArea::vertical()
                                .id_salt("update_notes_scroll")
                                .max_height(260.0)
                                .show(ui, |ui| {
                                    ui.label(
                                        RichText::new(&info.body)
                                            .size(11.5)
                                            .color(theme::TEXT),
                                    );
                                });
                        }
                    }
                    Err(err) => {
                        ui.label(RichText::new(err).size(11.5).color(theme::ERROR));
                    }
                }
            }
        });

    if save_repo {
        app.save_config();
    }
    if trigger_check {
        app.check_github_update();
    }
    if let Some(url) = install_url {
        app.install_update_and_restart(url);
    }
    if let Some(url) = open_url {
        let mut cmd = Command::new("cmd");
        cmd.args(["/C", "start", "", &url]);
        #[cfg(target_os = "windows")]
        cmd.creation_flags(0x0800_0000);
        let _ = cmd.spawn();
    }
}

fn show_shortcuts(app: &mut VersioningApp, ui: &mut egui::Ui) {
    let mut save_kb = false;
    let mut reset_kb = false;

    egui::Frame::new()
        .fill(theme::PANEL)
        .stroke(egui::Stroke::new(1.0_f32, theme::BORDER))
        .corner_radius(egui::CornerRadius::same(8))
        .inner_margin(egui::Margin::symmetric(16, 14))
        .show(ui, |ui| {
            ui.set_max_width(480.0);
            ui.label(
                RichText::new("Format: Ctrl+F, Alt+Down, Space, S, etc.")
                    .size(11.0)
                    .color(theme::MUTED),
            );
            ui.add_space(8.0);
            egui::Grid::new("settings_kb_grid")
                .num_columns(2)
                .spacing([24.0, 8.0])
                .show(ui, |ui| {
                    for (label, val) in [
                        ("Quick Find", &mut app.keybindings.quick_find),
                        ("Next File", &mut app.keybindings.next_file),
                        ("Prev File", &mut app.keybindings.prev_file),
                        ("Review & Next", &mut app.keybindings.review_and_next),
                        ("Next Hunk", &mut app.keybindings.next_hunk),
                        ("Prev Hunk", &mut app.keybindings.prev_hunk),
                        ("Save Edit", &mut app.keybindings.save_edit),
                        ("Zoom In", &mut app.keybindings.zoom_in),
                        ("Zoom Out", &mut app.keybindings.zoom_out),
                        ("Zoom Reset", &mut app.keybindings.zoom_reset),
                    ] {
                        ui.label(RichText::new(label).size(12.0).color(theme::TEXT));
                        ui.add_sized(
                            Vec2::new(160.0, 24.0),
                            egui::TextEdit::singleline(val),
                        );
                        ui.end_row();
                    }
                });
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                if ui.button("Save").clicked() {
                    save_kb = true;
                }
                if ui.button("Reset Defaults").clicked() {
                    reset_kb = true;
                }
            });
        });

    if reset_kb {
        app.keybindings = KeyBindings::default();
        app.save_config();
        app.status_banner = "Shortcuts reset to defaults".into();
    } else if save_kb {
        app.save_config();
        app.status_banner = "Shortcuts saved".into();
    }
}

fn show_changelog(ui: &mut egui::Ui) {
    egui::Frame::new()
        .fill(theme::PANEL)
        .stroke(egui::Stroke::new(1.0_f32, theme::BORDER))
        .corner_radius(egui::CornerRadius::same(8))
        .inner_margin(egui::Margin::symmetric(16, 14))
        .show(ui, |ui| {
            ScrollArea::vertical()
                .id_salt("settings_changelog_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    for line in include_str!("../../CHANGELOG.md").lines() {
                        if let Some(h) = line.strip_prefix("# ") {
                            ui.label(RichText::new(h).strong().size(15.0).color(theme::TEXT));
                            ui.add_space(4.0);
                        } else if let Some(h) = line.strip_prefix("## ") {
                            ui.add_space(6.0);
                            ui.label(RichText::new(h).strong().size(12.5).color(theme::ACCENT));
                        } else if line.trim().is_empty() {
                            ui.add_space(3.0);
                        } else {
                            ui.label(RichText::new(line).size(11.5).color(theme::TEXT));
                        }
                    }
                });
        });
}
