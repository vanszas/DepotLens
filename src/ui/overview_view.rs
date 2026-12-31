use eframe::egui::{self, RichText, Vec2};

use crate::app::{Page, VersioningApp};
use crate::theme;
use crate::ui::icons::{self, Icon};

pub fn show(app: &mut VersioningApp, ui: &mut egui::Ui) {
    egui::ScrollArea::vertical()
        .id_salt("overview_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            // Constrain centered workspace (max-width: 1120)
            let w = ui.available_width();
            let max_w = 1080.0_f32;
            let pad = ((w - max_w) * 0.5).max(0.0);
            ui.horizontal(|ui| {
                if pad > 0.0 {
                    ui.add_space(pad);
                }
                ui.vertical(|ui| {
                    ui.set_width((w - pad * 2.0).max(280.0));
                    show_inner(app, ui);
                });
            });
        });
}

fn show_inner(app: &mut VersioningApp, ui: &mut egui::Ui) {
    ui.add_space(4.0);
    let total_compared = app
        .compare_stats
        .as_ref()
        .map(|s| s.total)
        .unwrap_or_else(|| app.compare_entries.len());
    let total_diff = app
        .compare_stats
        .as_ref()
        .map(|s| s.modified + s.only_left + s.only_right + s.binary_diff)
        .unwrap_or_else(|| app.compare_progress.changed_total());
    let p4_opened = app.p4_snapshot.as_ref().map(|s| s.opened.len()).unwrap_or(0);
    let p4_cls = app.p4_snapshot.as_ref().map(|s| s.changes.len()).unwrap_or(0);

    // Project panel cards with 44x44 icon tiles
    let lp = app.left_path.clone();
    let badge_a = app.cached_p4_badge(&lp);
    if project_panel(ui, "A", theme::ACCENT, Icon::Folder, &mut app.left_path, badge_a) {
        app.refresh_badge_cache();
    }

    let rp = app.right_path.clone();
    let badge_b = app.cached_p4_badge(&rp);
    if project_panel(ui, "B", theme::ADDED, Icon::FolderOpen, &mut app.right_path, badge_b) {
        app.refresh_badge_cache();
    }

    // Signature .next-step accent action strip (#212c3a / #40516a)
    theme::next_step_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
            if icons::button(ui, Icon::Play, Vec2::new(42.0, 36.0), false, true, "Compare A vs B")
                .clicked()
            {
                app.page = Page::Compare;
                app.start_compare();
            }
            if icons::button(ui, Icon::Swap, Vec2::new(38.0, 36.0), false, false, "Swap A / B")
                .clicked()
            {
                std::mem::swap(&mut app.left_path, &mut app.right_path);
                app.save_config();
            }
            if icons::button(ui, Icon::Perforce, Vec2::new(38.0, 36.0), false, false, "Inspect P4 (A)")
                .clicked()
            {
                app.p4_config.workspace_dir = app.left_path.clone();
                app.page = Page::Perforce;
                app.refresh_p4();
            }
            if icons::button(ui, Icon::Mcp, Vec2::new(38.0, 36.0), false, false, "MCP Config")
                .clicked()
            {
                app.page = Page::Mcp;
            }
        });
    });

    // Clean .metrics row (3 columns on wide, 2 on compact)
    let cols_n = if ui.available_width() >= 680.0 { 4 } else { 2 };
    ui.columns(cols_n, |cols| {
        metric_card(&mut cols[0], Icon::Folder, &total_compared.to_string(), "Scanned");
        metric_card(&mut cols[1], Icon::Compare, &total_diff.to_string(), "Changed");
        if cols_n == 4 {
            metric_card(&mut cols[2], Icon::Perforce, &p4_opened.to_string(), "P4 Open");
            metric_card(&mut cols[3], Icon::Hunk, &p4_cls.to_string(), "P4 CL");
        }
    });
    if cols_n == 2 {
        ui.columns(2, |cols| {
            metric_card(&mut cols[0], Icon::Perforce, &p4_opened.to_string(), "P4 Open");
            metric_card(&mut cols[1], Icon::Hunk, &p4_cls.to_string(), "P4 CL");
        });
    }

    // Recent workspaces panel
    if !app.recent_paths.is_empty() {
        theme::panel_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            let recents = app.recent_paths.clone();
            for p in recents {
                let (lbl, fg, bg) = app.cached_p4_badge(&p);
                ui.horizontal(|ui| {
                    theme::badge(ui, lbl, fg, bg);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        if ui.small_button("B").on_hover_text("Set as Project B").clicked() {
                            app.right_path = p.clone();
                            app.save_config();
                        }
                        if ui.small_button("A").on_hover_text("Set as Project A").clicked() {
                            app.left_path = p.clone();
                            app.save_config();
                        }
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            ui.add(
                                egui::Label::new(RichText::new(&p).size(12.5).color(theme::TEXT))
                                    .truncate(),
                            )
                            .on_hover_text(&p);
                        });
                    });
                });
            }
        });
    }
}

fn metric_card(ui: &mut egui::Ui, icon: Icon, value: &str, tip: &str) {
    theme::panel_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            theme::icon_tile(ui, 38.0, icon, theme::ACCENT);
            ui.add_space(4.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.label(RichText::new(value).size(24.0).strong().color(theme::TEXT));
                ui.label(RichText::new(tip).size(11.5).color(theme::MUTED));
            });
        })
        .response
        .on_hover_text(tip);
    });
}

fn project_panel(
    ui: &mut egui::Ui,
    tag: &str,
    tag_color: egui::Color32,
    icon: Icon,
    path: &mut String,
    badge: (&'static str, egui::Color32, egui::Color32),
) -> bool {
    let mut changed = false;
    theme::panel_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            theme::icon_tile(ui, 42.0, icon, tag_color);
            ui.add_space(4.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                ui.horizontal(|ui| {
                    ui.label(RichText::new(tag).size(14.0).strong().color(tag_color));
                    theme::badge(ui, badge.0, badge.1, badge.2);
                });
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if icons::button(
                            ui,
                            Icon::FolderOpen,
                            Vec2::splat(30.0),
                            false,
                            false,
                            "Browse",
                        )
                        .clicked()
                        {
                            if let Some(chosen) = rfd::FileDialog::new().pick_folder() {
                                *path = chosen.to_string_lossy().to_string();
                                changed = true;
                            }
                        }
                        let w = ui.available_width().max(80.0);
                        let resp = ui.add_sized(
                            Vec2::new(w, 30.0),
                            egui::TextEdit::singleline(path).hint_text("Path..."),
                        );
                        if resp.lost_focus() {
                            changed = true;
                        }
                    });
                });
            });
        });
    });
    changed
}
