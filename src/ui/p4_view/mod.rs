use eframe::egui::{self, Color32, RichText, ScrollArea, UiBuilder, Vec2};
use rayon::prelude::*;
use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::sync::atomic::Ordering;

use crate::app::{
    CompareFilter, DiffMode, P4ConfirmAction, P4RightTab, P4RowItem, P4SubTab, ScopeTarget,
    VersioningApp,
};
use crate::compare::is_code_ext;
use crate::theme;
use crate::ui::icons::{self, Icon};
use crate::ui::workspace_shell;
use crate::win_walk;


mod console;
mod depot_tree;
mod left_pane;
mod local_history;
mod modals;
mod right_pane;
mod tabs;
mod upload_review;
use console::*;
use left_pane::*;
use modals::*;
use right_pane::*;
use tabs::*;

pub fn show_local_activity_page(app: &mut VersioningApp, ui: &mut egui::Ui) {
    local_history::show_activity_page(app, ui);
}

pub(super) fn resolve_p4_local_size(
    ws_dir: &str,
    full_path: &str,
    rel_path: &str,
    cache: &mut HashMap<String, Option<u64>>,
) -> Option<u64> {
    if let Some(v) = cache.get(rel_path) {
        return *v;
    }
    let sz = std::fs::metadata(full_path)
        .ok()
        .filter(|m| m.is_file())
        .map(|m| m.len())
        .or_else(|| {
            if ws_dir.is_empty() {
                None
            } else {
                std::fs::metadata(Path::new(ws_dir).join(rel_path))
                    .ok()
                    .filter(|m| m.is_file())
                    .map(|m| m.len())
            }
        });
    cache.insert(rel_path.to_string(), sz);
    sz
}

pub(super) fn fmt_compact(n: usize) -> String {
    if n >= 1000 {
        format!("{:.1}k", n as f64 / 1000.0)
    } else {
        n.to_string()
    }
}

pub(super) fn ensure_p4_cache(app: &mut VersioningApp) {
    let opened_len = app.p4_snapshot.as_ref().map(|s| s.opened.len()).unwrap_or(0);
    let sig = (
        app.p4_status_lines.len(),
        opened_len,
        app.reviewed_files.len(),
        app.p4_status_filter,
        app.p4_target,
        app.p4_code_only,
        app.hide_reviewed,
        app.sort_by_size,
        app.p4_active_scope.clone(),
        app.p4_active_sub_scope.clone(),
        app.p4_files_search.clone(),
    );
    if !app.p4_cache_dirty && app.p4_last_cache_sig == sig {
        return;
    }
    let only_stream_grew = app.p4_status_busy
        && app.p4_last_cache_sig.2 == sig.2
        && app.p4_last_cache_sig.3 == sig.3
        && app.p4_last_cache_sig.4 == sig.4
        && app.p4_last_cache_sig.5 == sig.5
        && app.p4_last_cache_sig.6 == sig.6
        && app.p4_last_cache_sig.7 == sig.7
        && app.p4_last_cache_sig.8 == sig.8
        && app.p4_last_cache_sig.9 == sig.9
        && app.p4_last_cache_sig.10 == sig.10;
    if only_stream_grew && app.p4_last_cache_rebuild.elapsed().as_millis() < 200 {
        return;
    }

    let ws_norm = app
        .p4_config
        .workspace_dir
        .trim()
        .trim_end_matches(&['\\', '/'][..])
        .replace('\\', "/")
        .to_ascii_lowercase();
    let stream_norm = app
        .p4_snapshot
        .as_ref()
        .and_then(|s| s.info.get("Client stream"))
        .map(|s| s.trim().trim_end_matches('/').to_ascii_lowercase())
        .unwrap_or_default();

    let to_rel = |p: &str| -> String {
        let norm = p.replace('\\', "/");
        let lower = norm.to_ascii_lowercase();
        if !ws_norm.is_empty() && lower.starts_with(&ws_norm) {
            return norm[ws_norm.len()..].trim_start_matches('/').to_string();
        }
        if !stream_norm.is_empty() && lower.starts_with(&stream_norm) {
            return norm[stream_norm.len()..].trim_start_matches('/').to_string();
        }
        if let Some(after) = norm.strip_prefix("//") {
            let mut parts = after.splitn(3, '/');
            let _ = parts.next();
            let _ = parts.next();
            if let Some(rest) = parts.next() {
                return rest.to_string();
            }
        }
        norm.trim_start_matches('/').to_string()
    };

    let q = app.p4_files_search.trim().to_ascii_lowercase();
    let scope_prefix = if app.p4_active_scope.is_empty() || app.p4_active_scope == "(root)" {
        String::new()
    } else {
        format!("{}/", app.p4_active_scope)
    };
    let sub_prefix = if !app.p4_active_scope.is_empty() && !app.p4_active_sub_scope.is_empty() {
        format!("{}/{}/", app.p4_active_scope, app.p4_active_sub_scope)
    } else {
        String::new()
    };

    let mut mod_cnt = 0usize;
    let mut add_cnt = 0usize;
    let mut del_cnt = 0usize;
    let mut total_cnt = 0usize;
    let mut proj_total = 0usize;
    let mut eng_total = 0usize;
    let mut all_total = 0usize;
    let mut scope_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut sub_counts: BTreeMap<String, usize> = BTreeMap::new();
    let dir_sig = (app.p4_status_lines.len(), opened_len, app.p4_code_only);
    let rebuild_dir_counts = app.p4_dir_counts_sig != dir_sig;
    let mut dir_counts: HashMap<String, usize> = if rebuild_dir_counts {
        HashMap::new()
    } else {
        HashMap::new()
    };
    let mut opened_seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut visible: Vec<P4RowItem> = Vec::new();
    let single_proj_prefix = if app.p4_target == ScopeTarget::Project
        && app.p4_active_scope.is_empty()
        && app.p4_detected_game_dirs.len() == 1
    {
        format!("{}/", app.p4_detected_game_dirs[0])
    } else {
        String::new()
    };

    let mut process = |raw_path: &str, tag: &'static str, col: Color32, kind: CompareFilter, is_opened: bool| {
        let rel = to_rel(raw_path);
        let rel_low = rel.to_ascii_lowercase();
        if is_opened {
            if !opened_seen.insert(rel_low.clone()) {
                return;
            }
        } else if !opened_seen.is_empty() && opened_seen.contains(&rel_low) {
            return;
        }
        if app.p4_code_only && !is_code_ext(&rel) {
            return;
        }
        // Aggregate O(1) changed-file counts for ancestor folders (depth 1..=3) ONLY when source changes
        if rebuild_dir_counts {
            let mut slash_pos = 0usize;
            let mut depth = 0usize;
            while depth < 3 {
                if let Some(off) = rel_low[slash_pos..].find('/') {
                    let end = slash_pos + off;
                    *dir_counts.entry(rel_low[..end].to_string()).or_insert(0) += 1;
                    slash_pos = end + 1;
                    depth += 1;
                } else {
                    break;
                }
            }
        }
        let top = rel.split_once('/').map(|(t, _)| t).unwrap_or("(root)");
        let is_eng = rel_low.starts_with("engine/");
        let is_proj = if !app.p4_detected_game_dirs.is_empty() {
            app.p4_detected_game_dirs.iter().any(|g| g.eq_ignore_ascii_case(top))
        } else {
            !is_eng
        };
        all_total += 1;
        if is_eng {
            eng_total += 1;
        }
        if is_proj {
            proj_total += 1;
        }
        let in_target = match app.p4_target {
            ScopeTarget::All => true,
            ScopeTarget::Engine => is_eng,
            ScopeTarget::Project => is_proj,
        };
        if !in_target {
            return;
        }
        *scope_counts.entry(top.to_string()).or_insert(0) += 1;
        if !scope_prefix.is_empty()
            && rel.len() >= scope_prefix.len()
            && rel[..scope_prefix.len()].eq_ignore_ascii_case(&scope_prefix)
        {
            let rest = &rel[scope_prefix.len()..];
            if let Some((sub, _)) = rest.split_once('/') {
                *sub_counts.entry(sub.to_string()).or_insert(0) += 1;
            }
        } else if !single_proj_prefix.is_empty()
            && rel.len() > single_proj_prefix.len()
            && rel[..single_proj_prefix.len()].eq_ignore_ascii_case(&single_proj_prefix)
        {
            let rest = &rel[single_proj_prefix.len()..];
            if let Some((sub, _)) = rest.split_once('/') {
                *sub_counts.entry(sub.to_string()).or_insert(0) += 1;
            }
        }
        if app.hide_reviewed && app.reviewed_files.contains(&rel) {
            return;
        }
        if !app.p4_active_scope.is_empty() {
            if app.p4_active_scope == "(root)" {
                if rel.contains('/') {
                    return;
                }
            } else if rel.len() < scope_prefix.len()
                || !rel[..scope_prefix.len()].eq_ignore_ascii_case(&scope_prefix)
            {
                return;
            }
        }
        if !sub_prefix.is_empty()
            && (rel.len() < sub_prefix.len()
                || !rel[..sub_prefix.len()].eq_ignore_ascii_case(&sub_prefix))
        {
            return;
        }
        if !q.is_empty() && !rel_low.contains(&q) {
            return;
        }
        // Count M / + / - / All for the ACTIVE folder/filter scope
        total_cnt += 1;
        match kind {
            CompareFilter::Modified => mod_cnt += 1,
            CompareFilter::OnlyRight => add_cnt += 1,
            CompareFilter::OnlyLeft => del_cnt += 1,
            _ => {}
        }
        let ok_status = match app.p4_status_filter {
            CompareFilter::Changed | CompareFilter::All => true,
            f => kind == f,
        };
        if !ok_status {
            return;
        }
        visible.push(P4RowItem {
            full_path: raw_path.to_string(),
            rel_path: rel,
            tag,
            col,
            kind,
        });
    };

    if let Some(ref snap) = app.p4_snapshot {
        for o in &snap.opened {
            let (tag, col, kind) = if o.action.contains("add") {
                ("+", theme::ADDED, CompareFilter::OnlyRight)
            } else if o.action.contains("delete") {
                ("-", theme::ERROR, CompareFilter::OnlyLeft)
            } else {
                ("M", theme::WARN, CompareFilter::Modified)
            };
            process(&o.depot_path, tag, col, kind, true);
        }
    }
    for line in &app.p4_status_lines {
        let (tag, col, kind, raw_path) = if let Some(rest) = line.strip_prefix("D ") {
            ("-", theme::ERROR, CompareFilter::OnlyLeft, rest.trim())
        } else if let Some(rest) = line.strip_prefix("M ") {
            ("M", theme::MODIFIED, CompareFilter::Modified, rest.trim())
        } else if let Some(rest) = line.strip_prefix("A ") {
            ("+", theme::ADDED, CompareFilter::OnlyRight, rest.trim())
        } else {
            ("M", theme::MODIFIED, CompareFilter::Modified, line.trim())
        };
        process(raw_path, tag, col, kind, false);
    }

    if app.sort_by_size && !visible.is_empty() {
        let ws_dir = app.p4_config.workspace_dir.trim();
        let missing: Vec<(String, String)> = visible
            .iter()
            .filter(|it| !app.p4_file_size_cache.contains_key(&it.rel_path))
            .map(|it| (it.full_path.clone(), it.rel_path.clone()))
            .collect();
        if !missing.is_empty() {
            let computed: Vec<(String, Option<u64>)> = missing
                .par_iter()
                .map(|(full, rel)| {
                    let sz = std::fs::metadata(full)
                        .ok()
                        .filter(|m| m.is_file())
                        .map(|m| m.len())
                        .or_else(|| {
                            if ws_dir.is_empty() {
                                None
                            } else {
                                std::fs::metadata(Path::new(ws_dir).join(rel))
                                    .ok()
                                    .filter(|m| m.is_file())
                                    .map(|m| m.len())
                            }
                        });
                    (rel.clone(), sz)
                })
                .collect();
            for (rel, sz) in computed {
                app.p4_file_size_cache.insert(rel, sz);
            }
        }
        let cache = &app.p4_file_size_cache;
        visible.sort_by(|a, b| {
            let sa = cache.get(&a.rel_path).and_then(|v| *v).unwrap_or(0);
            let sb = cache.get(&b.rel_path).and_then(|v| *v).unwrap_or(0);
            sb.cmp(&sa).then_with(|| a.rel_path.cmp(&b.rel_path))
        });
    }

    app.p4_visible_items = visible;
    app.p4_scope_pills = scope_counts.into_iter().collect();
    app.p4_sub_scope_pills = sub_counts.into_iter().collect();
    if rebuild_dir_counts {
        app.p4_changed_dir_counts = dir_counts;
        app.p4_dir_counts_sig = dir_sig;
    }
    app.p4_counts = (mod_cnt, add_cnt, del_cnt, total_cnt);
    app.p4_target_totals = (proj_total, eng_total, all_total);
    app.p4_last_cache_sig = sig;
    app.p4_cache_dirty = false;
    app.p4_last_cache_rebuild = std::time::Instant::now();
}

pub(super) fn render_mode_segmented_toggle(app: &mut VersioningApp, ui: &mut egui::Ui) {
    let is_write = app.p4_dev_mode;
    egui::Frame::new()
        .fill(Color32::from_rgb(0x11, 0x13, 0x18))
        .stroke(egui::Stroke::new(1.0_f32, theme::BORDER))
        .corner_radius(egui::CornerRadius::same(5))
        .inner_margin(egui::Margin::same(2))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for (target_write, icon, label, active_fg, active_bg, tip) in [
                    (
                        false,
                        Icon::Lock,
                        "Read-Only",
                        theme::ADDED,
                        theme::ADDED_BG,
                        "Safe mode (read-only review; cannot edit or submit)",
                    ),
                    (
                        true,
                        Icon::Unlock,
                        "Write",
                        theme::WARN,
                        Color32::from_rgba_unmultiplied(251, 191, 36, 40),
                        "Write mode enabled (unlocks Sync, Reconcile, Shelve, Submit)",
                    ),
                ] {
                    let active = is_write == target_write;
                    let fg = if active { active_fg } else { theme::MUTED };
                    let bg = if active { active_bg } else { Color32::TRANSPARENT };
                    let (rect, resp) = ui.allocate_exact_size(Vec2::new(78.0, 20.0), egui::Sense::click());
                    if resp.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    if active || resp.hovered() {
                        let fill = if active { bg } else { Color32::from_rgb(0x1c, 0x20, 0x28) };
                        ui.painter().rect_filled(rect, egui::CornerRadius::same(4), fill);
                    }
                    if active {
                        ui.painter().rect_stroke(
                            rect,
                            egui::CornerRadius::same(4),
                            egui::Stroke::new(1.0_f32, active_fg),
                            egui::StrokeKind::Inside,
                        );
                    }
                    let ir = egui::Rect::from_center_size(
                        egui::Pos2::new(rect.left() + 12.0, rect.center().y),
                        Vec2::splat(11.0),
                    );
                    icons::paint(ui.painter(), ir, icon, fg);
                    ui.painter().text(
                        egui::Pos2::new(rect.left() + 21.0, rect.center().y),
                        egui::Align2::LEFT_CENTER,
                        label,
                        egui::FontId::proportional(10.5),
                        fg,
                    );
                    if resp.on_hover_text(tip).clicked() && is_write != target_write {
                        app.p4_dev_mode = target_write;
                    }
                }
            });
        });
}

pub(super) fn render_dynamic_sync_button(app: &mut VersioningApp, ui: &mut egui::Ui) {
    let opened_cnt = app.p4_snapshot.as_ref().map(|s| s.opened.len()).unwrap_or(0);
    let _checked_cnt = app.p4_checked_count(app.p4_visible_items.len());
    let busy = app.p4_busy || app.p4_status_busy || app.p4_write_busy;

    if busy {
        let (rect, _) = ui.allocate_exact_size(Vec2::new(96.0, 24.0), egui::Sense::hover());
        ui.painter().rect_filled(rect, egui::CornerRadius::same(5), Color32::from_rgb(0x1e, 0x24, 0x2e));
        ui.painter().rect_stroke(
            rect,
            egui::CornerRadius::same(5),
            egui::Stroke::new(1.0_f32, theme::BORDER),
            egui::StrokeKind::Inside,
        );
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            "Syncing...",
            egui::FontId::proportional(11.0),
            theme::ACCENT,
        );
        return;
    }

    if app.p4_dev_mode && opened_cnt > 0 {
        let label = format!("Submit ({opened_cnt})");
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(98.0, 24.0), egui::Sense::click());
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let bg = if resp.hovered() {
            Color32::from_rgb(0x1d, 0x4e, 0xd8)
        } else {
            Color32::from_rgb(0x25, 0x63, 0xeb)
        };
        ui.painter().rect_filled(rect, egui::CornerRadius::same(5), bg);
        let ir = egui::Rect::from_center_size(
            egui::Pos2::new(rect.left() + 14.0, rect.center().y),
            Vec2::splat(12.0),
        );
        icons::paint(ui.painter(), ir, Icon::Upload, Color32::WHITE);
        ui.painter().text(
            egui::Pos2::new(rect.left() + 26.0, rect.center().y),
            egui::Align2::LEFT_CENTER,
            label,
            egui::FontId::proportional(11.0),
            Color32::WHITE,
        );
        if resp
            .on_hover_text("Open Upload Review & Safe-Upload Guard modal")
            .clicked()
        {
            app.open_p4_submit_modal();
        }
    } else if app.p4_dev_mode {
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(104.0, 24.0), egui::Sense::click());
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let bg = if resp.hovered() {
            Color32::from_rgb(0x2c, 0x31, 0x3c)
        } else {
            Color32::from_rgb(0x21, 0x25, 0x2d)
        };
        ui.painter().rect_filled(rect, egui::CornerRadius::same(5), bg);
        ui.painter().rect_stroke(
            rect,
            egui::CornerRadius::same(5),
            egui::Stroke::new(1.0_f32, theme::BORDER),
            egui::StrokeKind::Inside,
        );
        let ir = egui::Rect::from_center_size(
            egui::Pos2::new(rect.left() + 13.0, rect.center().y),
            Vec2::splat(11.5),
        );
        icons::paint(ui.painter(), ir, Icon::Down, theme::TEXT);
        ui.painter().text(
            egui::Pos2::new(rect.left() + 24.0, rect.center().y),
            egui::Align2::LEFT_CENTER,
            "Sync Preview",
            egui::FontId::proportional(10.8),
            theme::TEXT,
        );
        let tip = match app.p4_last_sync_check {
            Some(t) => format!("Check server updates (p4 sync -n) • last checked {}s ago", t.elapsed().as_secs()),
            None => "Check server updates (p4 sync -n)".to_string(),
        };
        if resp.on_hover_text(tip).clicked() {
            app.p4_last_sync_check = Some(std::time::Instant::now());
            app.preview_p4_sync(String::new());
        }
    }
}

pub fn show(app: &mut VersioningApp, ui: &mut egui::Ui) {
    // 1. Collapsible 1-line P4 Connection Bar
    let connected = app.p4_snapshot.is_some();
    let show_full_form = !connected || app.p4_show_conn_form;

    let frame_resp = egui::Frame::new()
        .fill(theme::SIDEBAR)
        .stroke(egui::Stroke::new(1.0_f32, theme::BORDER))
        .inner_margin(egui::Margin::symmetric(10, 5))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            if !show_full_form {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        if icons::button(ui, Icon::Settings, Vec2::splat(22.0), false, false, "Edit P4 connection").clicked() {
                            app.p4_show_conn_form = true;
                        }
                        if icons::button(
                            ui,
                            Icon::Terminal,
                            Vec2::splat(22.0),
                            app.console_open,
                            app.p4_write_busy,
                            "Live Console Log",
                        )
                        .clicked()
                        {
                            app.console_open = !app.console_open;
                        }
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("Preview Upload")
                                        .size(10.5)
                                        .color(theme::ACCENT),
                                )
                                .fill(Color32::from_rgb(0x16, 0x22, 0x33))
                                .stroke(egui::Stroke::new(1.0_f32, theme::BORDER))
                                .corner_radius(egui::CornerRadius::same(4))
                                .min_size(Vec2::new(92.0, 22.0)),
                            )
                            .on_hover_text("Simulate upload plan, benchmark network, and preview phases without uploading")
                            .clicked()
                        {
                            app.open_p4_upload_preview(true);
                        }
                        if app.p4_dev_mode {
                            ui.menu_button("•••", |ui| {
                                ui.set_min_width(210.0);
                                if ui.button("Sync Preview (p4 sync -n)").clicked() {
                                    app.p4_last_sync_check = Some(std::time::Instant::now());
                                    app.preview_p4_sync(String::new());
                                    ui.close_menu();
                                }
                                if ui.button("Reconcile Preview (p4 reconcile -n)").clicked() {
                                    app.preview_p4_reconcile(String::new());
                                    ui.close_menu();
                                }
                                if ui.button("Check Conflicts (p4 resolve -n)").clicked() {
                                    app.preview_p4_resolve(String::new());
                                    ui.close_menu();
                                }
                                ui.separator();
                                if ui.button("Shelve Default CL (p4 shelve)").clicked() {
                                    app.run_p4_write("p4 shelve".into(), |cfg, dev| {
                                        crate::vcs_p4::p4_shelve(&cfg, dev)
                                    });
                                    ui.close_menu();
                                }
                                if ui.button("Unshelve Changelist...").clicked() {
                                    app.p4_confirm = Some(P4ConfirmAction::Unshelve);
                                    ui.close_menu();
                                }
                                if ui.button("New Pending Changelist...").clicked() {
                                    app.p4_confirm = Some(P4ConfirmAction::NewChangelist);
                                    ui.close_menu();
                                }
                                ui.separator();
                                if ui.button("Revert Unchanged (p4 revert -a)").clicked() {
                                    app.p4_confirm = Some(P4ConfirmAction::Revert {
                                        path: "...".into(),
                                        unchanged_only: true,
                                    });
                                    ui.close_menu();
                                }
                            });
                            render_dynamic_sync_button(app, ui);
                        }
                        let tot_b: u64 = app.p4_storage_stats.iter().map(|s| s.size_bytes).sum();
                        let storage_tip = if tot_b > 0 {
                            format!("Disk Size / Folder Review ({})", crate::vcs_p4::format_size_bytes(tot_b))
                        } else {
                            "Disk Size / Folder Review".to_string()
                        };
                        let in_storage = app.p4_tab == P4SubTab::Storage;
                        if icons::button(ui, Icon::Storage, Vec2::splat(22.0), in_storage, false, &storage_tip).clicked() {
                            if in_storage {
                                app.p4_tab = P4SubTab::Pending;
                            } else {
                                app.p4_tab = P4SubTab::Storage;
                                if app.p4_storage_stats.is_empty() && !app.p4_health_busy {
                                    app.refresh_p4_health();
                                }
                            }
                        }
                        if icons::button(ui, Icon::Code, Vec2::splat(22.0), !in_storage, false, "Code Review (Changed)").clicked() {
                            app.p4_tab = P4SubTab::Pending;
                            app.p4_show_storage_panel = false;
                            if app.p4_file_diff.is_none() && !app.p4_visible_items.is_empty() {
                                let first = app.p4_visible_items[0].full_path.clone();
                                app.load_p4_diff(first);
                            }
                        }
                        if app.p4_busy || app.p4_write_busy {
                            ui.add(egui::Spinner::new().color(theme::ACCENT));
                        } else if icons::button(ui, Icon::Refresh, Vec2::splat(22.0), false, false, "Refresh P4").clicked() {
                            app.refresh_p4();
                            if app.p4_tab == P4SubTab::Storage {
                                app.refresh_p4_folder_drill();
                            }
                        }
                        if let Some((ok, ref msg)) = app.p4_login_msg {
                            let (fg, bg, short_lbl) = if ok {
                                (theme::ADDED, theme::ADDED_BG, "Ticket OK")
                            } else {
                                (theme::ERROR, theme::ERROR_BG, "Auth Err")
                            };
                            ui.add(
                                egui::Button::new(RichText::new(short_lbl).monospace().size(10.0).color(fg))
                                    .fill(bg)
                                    .stroke(egui::Stroke::new(1.0_f32, fg))
                                    .corner_radius(egui::CornerRadius::same(4))
                                    .min_size(Vec2::new(0.0, 18.0)),
                            )
                            .on_hover_text(msg);
                        }
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            render_mode_segmented_toggle(app, ui);
                            let user = app.p4_config.user.trim();
                            let client = app.p4_config.client.trim();
                            let stream = app
                                .p4_snapshot
                                .as_ref()
                                .and_then(|s| s.info.get("Client stream").map(String::as_str))
                                .unwrap_or("");
                            let summary = if !stream.is_empty() {
                                format!("{user}  •  {stream}  •  {client}")
                            } else {
                                format!("{user}  •  {client}  •  {}", app.p4_config.workspace_dir.trim())
                            };
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&summary)
                                        .monospace()
                                        .size(11.0)
                                        .color(theme::TEXT),
                                )
                                .truncate(),
                            )
                            .on_hover_text(summary);
                        });
                    });
                });
            } else {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
                    ui.label(RichText::new("WS").strong().size(11.0).color(theme::ACCENT));
                    ui.add_sized(
                        Vec2::new(170.0, 22.0),
                        egui::TextEdit::singleline(&mut app.p4_config.workspace_dir)
                            .hint_text("P4 root..."),
                    );
                    if icons::button(ui, Icon::FolderOpen, Vec2::splat(22.0), false, false, "Browse").clicked() {
                        if let Some(p) = rfd::FileDialog::new().pick_folder() {
                            let s = p.to_string_lossy().to_string();
                            app.p4_browse_dir = s.clone();
                            app.p4_config.workspace_dir = s;
                        }
                    }
                    ui.add_sized(
                        Vec2::new(150.0, 22.0),
                        egui::TextEdit::singleline(&mut app.p4_config.port).hint_text("Server"),
                    );
                    ui.add_sized(
                        Vec2::new(100.0, 22.0),
                        egui::TextEdit::singleline(&mut app.p4_config.user).hint_text("User"),
                    );
                    let pw_resp = ui.add_sized(
                        Vec2::new(95.0, 22.0),
                        egui::TextEdit::singleline(&mut app.p4_password)
                            .password(true)
                            .hint_text("Password"),
                    );
                    if pw_resp.lost_focus()
                        && ui.input(|i| i.key_pressed(egui::Key::Enter))
                        && !app.p4_busy
                        && !app.p4_password.is_empty()
                    {
                        app.login_p4();
                    }
                    ui.add_sized(
                        Vec2::new(135.0, 22.0),
                        egui::TextEdit::singleline(&mut app.p4_config.client).hint_text("Client"),
                    );
                    if app.p4_busy {
                        ui.add(egui::Spinner::new().color(theme::ACCENT));
                    } else if icons::button(ui, Icon::Refresh, Vec2::splat(22.0), false, true, "Connect / Refresh")
                        .clicked()
                    {
                        if !app.p4_password.is_empty() {
                            app.login_p4();
                        } else {
                            app.refresh_p4();
                        }
                    }
                    if connected && icons::button(ui, Icon::Up, Vec2::splat(22.0), false, false, "Hide connection form").clicked() {
                        app.p4_show_conn_form = false;
                    }
                    render_mode_segmented_toggle(app, ui);
                    if let Some((ok, ref msg)) = app.p4_login_msg {
                        let (fg, bg) = if ok {
                            (theme::ADDED, theme::ADDED_BG)
                        } else {
                            (theme::ERROR, theme::ERROR_BG)
                        };
                        theme::badge(ui, msg, fg, bg);
                    }
                });
            }
        });

    if app.p4_dev_mode {
        let r = frame_resp.response.rect;
        ui.painter().line_segment(
            [r.left_top(), r.right_top()],
            egui::Stroke::new(2.0_f32, theme::WARN),
        );
    }

    // 2. Thin inline progress bar when scanning P4 (real monotonic 0-100%)
    if app.p4_status_busy || app.p4_silent_busy {
        let elapsed = app
            .p4_status_started
            .map(|t| t.elapsed().as_secs_f32())
            .unwrap_or(0.0);
        let found = app.p4_status_lines.len();
        let done = app.p4_status_done_tasks.load(Ordering::Relaxed);
        let total = app.p4_status_total_tasks.load(Ordering::Relaxed);
        let pct_f = if total > 0 {
            (done as f32 / total as f32).clamp(0.05, 1.0)
        } else {
            0.08
        };
        let pct_i = (pct_f * 100.0).round() as u32;
        let info = format!(
            "P4 scan [{}] • {pct_i}% ({done}/{total}) • {found} found • {elapsed:.1}s",
            app.p4_scan_scope_label
        );
        workspace_shell::render_progress_bar(ui, pct_f, &info);
        ui.ctx().request_repaint();
    }

    // Build/reuse single-pass cached P4 view (ZERO per-frame allocation when idle/scrolling!)
    ensure_p4_cache(app);

    // Global Up/Down navigation in Changed mode
    if app.p4_tab == P4SubTab::Pending && !app.p4_visible_items.is_empty() && !ui.ctx().wants_keyboard_input() {
        let down = crate::app::shortcut_pressed(ui.ctx(), &app.keybindings.next_file);
        let up = crate::app::shortcut_pressed(ui.ctx(), &app.keybindings.prev_file);
        if down || up {
            let delta: isize = if down { 1 } else { -1 };
            let cur_pos = app
                .selected_p4_file
                .as_deref()
                .and_then(|s| app.p4_visible_items.iter().position(|it| it.full_path == s))
                .map(|i| i as isize)
                .unwrap_or(-1);
            let next = (cur_pos + delta).clamp(0, (app.p4_visible_items.len() - 1) as isize) as usize;
            let p = app.p4_visible_items[next].full_path.clone();
            app.p4_scroll_to_selected = true;
            app.load_p4_diff(p);
        }
    }

    // 3. Responsive Live Console (native resizable bottom panel) above remaining split pane
    if app.console_open {
        egui::TopBottomPanel::bottom("p4_live_console_panel")
            .resizable(true)
            .default_height(app.console_height.clamp(120.0, 360.0))
            .min_height(90.0)
            .max_height(460.0)
            .frame(
                egui::Frame::new()
                    .fill(Color32::from_rgb(0x0b, 0x0d, 0x11))
                    .stroke(egui::Stroke::new(1.0_f32, theme::BORDER))
                    .inner_margin(egui::Margin::symmetric(10, 6)),
            )
            .show_inside(ui, |ui| {
                render_p4_console_panel(app, ui);
            });
    }

    // 4. Flush 2-column split (shared workspace_shell) filling remaining area
    let (left_rect, right_rect) =
        workspace_shell::render_split_pane(ui, "p4_gh_splitter", &mut app.p4_split_ratio, 240.0);

    let visible_items_arc = std::mem::take(&mut app.p4_visible_items);
    let scope_pills = std::mem::take(&mut app.p4_scope_pills);
    let sub_scope_pills = std::mem::take(&mut app.p4_sub_scope_pills);
    let counts = app.p4_counts;
    let visible_refs: Vec<&P4RowItem> = visible_items_arc.iter().collect();
    render_p4_left_pane(
        app,
        ui,
        left_rect,
        &visible_refs,
        &scope_pills,
        &sub_scope_pills,
        counts,
    );
    let visible_paths: Vec<String> = if app.p4_file_diff.is_some() {
        visible_items_arc.iter().map(|it| it.full_path.clone()).collect()
    } else {
        Vec::new()
    };
    render_p4_right_pane(app, ui, right_rect, &visible_paths, &visible_refs);
    app.p4_visible_items = visible_items_arc;
    app.p4_scope_pills = scope_pills;
    app.p4_sub_scope_pills = sub_scope_pills;

    if let Some(dry_run) = app.p4_pending_preview_open.take() {
        app.open_p4_upload_preview(dry_run);
    }

    render_p4_confirm_modal(app, ui.ctx());
}

