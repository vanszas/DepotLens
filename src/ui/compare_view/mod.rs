use eframe::egui::{self, Color32, RichText, ScrollArea, Vec2, text::LayoutJob};
use std::path::Path;
use std::process::Command;
use std::sync::atomic::Ordering;

use crate::app::{CompareFilter, CompareMode, DiffMode, VersioningApp};
use crate::compare::{CompareStatus, DiffLineKind, DiffRow, DiffSegment, format_bytes};
use crate::theme;
use crate::ui::icons::{self, Icon};
use crate::ui::workspace_shell;

const TREE_ROW_H: f32 = 22.0;
const DIFF_ROW_H: f32 = 18.0;

pub(super) fn status_colors(status: CompareStatus) -> (Color32, Color32) {
    match status {
        CompareStatus::Identical => (theme::MUTED, theme::BTN),
        CompareStatus::Modified => (theme::MODIFIED, theme::MODIFIED_BG),
        CompareStatus::OnlyLeft => (theme::ERROR, theme::ERROR_BG),
        CompareStatus::OnlyRight => (theme::ADDED, theme::ADDED_BG),
        CompareStatus::BinaryDiff => (theme::WARN, theme::WARN_BG),
    }
}

pub(super) fn status_code(status: CompareStatus) -> &'static str {
    match status {
        CompareStatus::Identical => "=",
        CompareStatus::Modified => "M",
        CompareStatus::OnlyLeft => "A",
        CompareStatus::OnlyRight => "B",
        CompareStatus::BinaryDiff => "*",
    }
}

pub(super) fn open_in_shell(path: &Path) {
    let _ = Command::new("cmd")
        .args(["/C", "start", "", &path.to_string_lossy()])
        .spawn();
}

pub fn show(app: &mut VersioningApp, ui: &mut egui::Ui) {
    // Single flush top bar (GitHub Desktop style — zero nested card borders or duplicate P4 tab!)
    egui::Frame::new()
        .fill(theme::SIDEBAR)
        .stroke(egui::Stroke::new(1.0_f32, theme::BORDER))
        .inner_margin(egui::Margin::symmetric(10, 6))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    if app.compare_busy || app.compare_silent_busy {
                        if icons::button(ui, Icon::Stop, Vec2::splat(26.0), true, false, "Stop")
                            .clicked()
                        {
                            app.cancel_compare();
                        }
                    } else if icons::button(ui, Icon::Refresh, Vec2::splat(26.0), false, true, "Scan / Refresh A vs B")
                        .clicked()
                    {
                        if app.compare_show_storage {
                            app.refresh_compare_storage();
                        } else {
                            app.start_compare_force();
                        }
                    }
                    if icons::button(ui, Icon::Storage, Vec2::splat(26.0), app.compare_show_storage, false, "Compare Disk Size (A vs B Delta)")
                        .clicked()
                    {
                        app.compare_show_storage = !app.compare_show_storage;
                        if app.compare_show_storage && app.compare_storage_stats.is_empty() && !app.compare_storage_busy {
                            app.refresh_compare_storage();
                        }
                    }
                    let rem = ui.available_width();
                    let w_each = ((rem - 118.0) * 0.5).max(56.0);
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 5.0;
                        path_input(ui, "A", theme::ACCENT, &mut app.left_path, w_each);
                        if icons::button(ui, Icon::Swap, Vec2::splat(24.0), false, false, "Swap A / B")
                            .clicked()
                        {
                            std::mem::swap(&mut app.left_path, &mut app.right_path);
                        }
                        path_input(ui, "B", theme::ADDED, &mut app.right_path, w_each);
                    });
                });
            });
        });

    // Thin inline progress bar right beneath the top bar when scanning
    if app.compare_busy || app.compare_silent_busy {
        let p = &app.compare_progress;
        let phase = p.phase.load(Ordering::Relaxed);
        let pct_f = p.percent_01();
        let pct_i = (pct_f * 100.0).round().clamp(0.0, 100.0) as u32;
        let files = p.files_scanned.load(Ordering::Relaxed);
        let elapsed = app
            .compare_started
            .map(|t| t.elapsed().as_secs_f32())
            .unwrap_or(0.0);
        let prefix = if app.compare_silent_busy && !app.compare_busy { "Sync " } else { "" };
        let info = if phase == crate::compare::PHASE_HASHING {
            let df = p.hash_done_files.load(Ordering::Relaxed);
            let tf = p.hash_total_files.load(Ordering::Relaxed);
            format!("{prefix}{pct_i}% • XXH3 {df}/{tf} • {elapsed:.1}s")
        } else {
            let bd = p.branches_done.load(Ordering::Relaxed);
            let bt = p.branches_total.load(Ordering::Relaxed);
            format!("{prefix}{pct_i}% • {bd}/{bt} dirs • {files}f • {elapsed:.1}s")
        };
        workspace_shell::render_progress_bar(ui, pct_f, &info);
    }

    if let Some(ref err) = app.compare_error {
        egui::Frame::new()
            .fill(theme::ERROR_BG)
            .inner_margin(egui::Margin::symmetric(12, 8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new(err).color(theme::ERROR));
            });
        return;
    }

    // Flush 2-column split (shared workspace_shell)
    let (left_rect, right_rect) =
        workspace_shell::render_split_pane(ui, "gh_v_splitter", &mut app.compare_split_ratio, 220.0);

    if app.compare_mode == CompareMode::Local && app.flat_view && !ui.ctx().wants_keyboard_input() {
        if crate::app::shortcut_pressed(ui.ctx(), &app.keybindings.review_and_next) {
            app.review_and_next_compare();
        } else if crate::app::shortcut_pressed(ui.ctx(), &app.keybindings.next_file) {
            app.select_adjacent_file(1);
        } else if crate::app::shortcut_pressed(ui.ctx(), &app.keybindings.prev_file) {
            app.select_adjacent_file(-1);
        }
    }
    render_gh_tree_pane(app, ui, left_rect);
    render_gh_diff_pane(app, ui, right_rect);
}


pub(super) fn path_input(ui: &mut egui::Ui, tag: &str, color: Color32, value: &mut String, width: f32) {
    ui.label(RichText::new(tag).strong().color(color));
    ui.add_sized(
        Vec2::new(width.max(60.0), 24.0),
        egui::TextEdit::singleline(value).hint_text("Path..."),
    );
    if icons::button(ui, Icon::FolderOpen, Vec2::splat(24.0), false, false, "Browse").clicked() {
        if let Some(p) = rfd::FileDialog::new().pick_folder() {
            *value = p.to_string_lossy().to_string();
        }
    }
}


mod diff_pane;
mod sbs_folders;
mod tree_pane;
pub use diff_pane::render_diff_body_with_sources;
use diff_pane::{render_gh_diff_pane, short_root_label};
use sbs_folders::render_compare_sbs_folders;
use tree_pane::render_gh_tree_pane;
