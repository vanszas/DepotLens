use super::*;
use eframe::egui::{CursorIcon, ResizeDirection, ViewportCommand};

struct PaletteCmd {
    label: &'static str,
    hint: &'static str,
    id: u8,
}

const PALETTE_CMDS: &[PaletteCmd] = &[
    PaletteCmd { label: "> Perforce Workspace", hint: "Switch page", id: 0 },
    PaletteCmd { label: "> Local Compare (A vs B)", hint: "Switch page", id: 1 },
    PaletteCmd { label: "> MCP Server", hint: "Switch page", id: 2 },
    PaletteCmd { label: "> Settings", hint: "Updates / Shortcuts", id: 3 },
    PaletteCmd { label: "> Open Upload Review & Dry-Run", hint: "Plan & estimate", id: 4 },
    PaletteCmd { label: "> Recheck P4 Conflicts", hint: "p4 resolve -n", id: 5 },
    PaletteCmd { label: "> Toggle Live Console", hint: "Show / hide", id: 6 },
    PaletteCmd { label: "> Toggle Storage / .p4ignore", hint: "Analyzer", id: 7 },
    PaletteCmd { label: "> Toggle Write / Read-Only Mode", hint: "Safety switch", id: 8 },
    PaletteCmd { label: "> Refresh P4 Workspace", hint: "Rescan", id: 9 },
    PaletteCmd { label: "> View All Depots (//)", hint: "Browse & switch depots", id: 10 },
    PaletteCmd { label: "> Get Latest Revision (p4 sync)", hint: "Preview & sync", id: 11 },
    PaletteCmd { label: "> View Local Edit Log (SQLite)", hint: "History & diffs", id: 12 },
];

impl VersioningApp {
    pub(super) fn render_frameless_edge_resize(&self, ctx: &egui::Context) {
        if ctx.input(|i| i.viewport().maximized.unwrap_or(false)) {
            return;
        }
        let Some(pos) = ctx.input(|i| i.pointer.hover_pos()) else {
            return;
        };
        let sr = ctx.screen_rect();
        let m = 5.0;
        let left = pos.x <= sr.left() + m;
        let right = pos.x >= sr.right() - m;
        let top = pos.y <= sr.top() + m;
        let bottom = pos.y >= sr.bottom() - m;

        let (dir, cursor) = match (left, right, top, bottom) {
            (true, _, true, _) => (ResizeDirection::NorthWest, CursorIcon::ResizeNwSe),
            (_, true, true, _) => (ResizeDirection::NorthEast, CursorIcon::ResizeNeSw),
            (true, _, _, true) => (ResizeDirection::SouthWest, CursorIcon::ResizeNeSw),
            (_, true, _, true) => (ResizeDirection::SouthEast, CursorIcon::ResizeNwSe),
            (true, _, _, _) => (ResizeDirection::West, CursorIcon::ResizeHorizontal),
            (_, true, _, _) => (ResizeDirection::East, CursorIcon::ResizeHorizontal),
            (_, _, true, _) => (ResizeDirection::North, CursorIcon::ResizeVertical),
            (_, _, _, true) => (ResizeDirection::South, CursorIcon::ResizeVertical),
            _ => return,
        };
        ctx.set_cursor_icon(cursor);
        if ctx.input(|i| i.pointer.primary_pressed()) {
            ctx.send_viewport_cmd(ViewportCommand::BeginResize(dir));
        }
    }

    pub(super) fn render_quick_find_palette(&mut self, ctx: &egui::Context) {
        if !self.quick_find_open {
            return;
        }
        let mut close_qf = false;
        let mut pick_compare: Option<String> = None;
        let mut pick_p4: Option<String> = None;
        let mut run_cmd: Option<u8> = None;
        let raw_q = self.quick_find_query.trim().to_ascii_lowercase();
        let cmd_mode = raw_q.starts_with('>');
        let q = raw_q.trim_start_matches('>').trim();
        let is_p4 = self.page == Page::Perforce;

        let cmd_matches: Vec<&PaletteCmd> = if cmd_mode {
            PALETTE_CMDS
                .iter()
                .filter(|c| q.is_empty() || c.label.to_ascii_lowercase().contains(q))
                .collect()
        } else {
            Vec::new()
        };

        let file_matches: Vec<(String, String)> = if !cmd_mode {
            if is_p4 {
                self.p4_visible_items
                    .iter()
                    .filter(|it| q.is_empty() || it.rel_path.to_ascii_lowercase().contains(q))
                    .take(30)
                    .map(|it| (it.rel_path.clone(), it.full_path.clone()))
                    .collect()
            } else {
                self.compare_entries
                    .iter()
                    .filter(|e| {
                        e.status.is_changed()
                            && (q.is_empty() || e.rel_path.to_ascii_lowercase().contains(q))
                    })
                    .take(30)
                    .map(|e| (e.rel_path.clone(), e.rel_path.clone()))
                    .collect()
            }
        } else {
            Vec::new()
        };

        let total = if cmd_mode {
            cmd_matches.len()
        } else {
            file_matches.len()
        };
        if total > 0 {
            self.quick_find_idx = self.quick_find_idx.min(total - 1);
        } else {
            self.quick_find_idx = 0;
        }
        if ctx.input(|i| i.key_pressed(egui::Key::ArrowDown)) && total > 0 {
            self.quick_find_idx = (self.quick_find_idx + 1).min(total - 1);
        }
        if ctx.input(|i| i.key_pressed(egui::Key::ArrowUp)) {
            self.quick_find_idx = self.quick_find_idx.saturating_sub(1);
        }
        let enter = ctx.input(|i| i.key_pressed(egui::Key::Enter));

        egui::Window::new("Quick Find & Commands (Ctrl+F)")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_TOP, Vec2::new(0.0, 68.0))
            .default_width(540.0)
            .show(ctx, |ui| {
                let resp = ui.add_sized(
                    Vec2::new(516.0, 28.0),
                    egui::TextEdit::singleline(&mut self.quick_find_query)
                        .hint_text("Search files or type > for commands... (Enter to run, Esc to close)"),
                );
                resp.request_focus();
                ui.separator();
                if enter {
                    if cmd_mode {
                        if let Some(c) = cmd_matches.get(self.quick_find_idx) {
                            run_cmd = Some(c.id);
                            close_qf = true;
                        }
                    } else if let Some((_, full)) = file_matches.get(self.quick_find_idx) {
                        if is_p4 {
                            pick_p4 = Some(full.clone());
                        } else {
                            pick_compare = Some(full.clone());
                        }
                        close_qf = true;
                    }
                }
                egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                    if cmd_mode {
                        for (i, c) in cmd_matches.iter().enumerate() {
                            let act = i == self.quick_find_idx;
                            let r = ui.horizontal(|ui| {
                                let clicked = ui
                                    .selectable_label(act, RichText::new(c.label).size(11.5))
                                    .clicked();
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    ui.label(RichText::new(c.hint).monospace().size(10.0).color(theme::MUTED));
                                });
                                clicked
                            });
                            if r.inner {
                                run_cmd = Some(c.id);
                                close_qf = true;
                            }
                        }
                    } else {
                        for (i, (label, full)) in file_matches.iter().enumerate() {
                            let act = i == self.quick_find_idx;
                            if ui
                                .selectable_label(act, RichText::new(label).monospace().size(11.5))
                                .clicked()
                            {
                                if is_p4 {
                                    pick_p4 = Some(full.clone());
                                } else {
                                    pick_compare = Some(full.clone());
                                }
                                close_qf = true;
                            }
                        }
                        if q.is_empty() {
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new("Tip: type > to jump to pages, Upload Review, Console, or Storage.")
                                    .size(10.0)
                                    .color(theme::MUTED),
                            );
                        }
                    }
                });
            });

        if close_qf {
            self.quick_find_open = false;
        }
        if let Some(id) = run_cmd {
            match id {
                0 => self.page = Page::Perforce,
                1 => self.page = Page::Compare,
                2 => self.page = Page::Mcp,
                3 => self.page = Page::Settings,
                4 => {
                    self.page = Page::Perforce;
                    self.open_p4_upload_preview(false);
                }
                5 => self.check_p4_submit_conflicts(),
                6 => self.console_open = !self.console_open,
                7 => self.p4_show_storage_panel = !self.p4_show_storage_panel,
                8 => self.p4_dev_mode = !self.p4_dev_mode,
                9 => {
                    self.refresh_p4();
                    self.scan_p4_changed_force();
                }
                10 => {
                    self.page = Page::Perforce;
                    self.p4_tab = P4SubTab::Depot;
                    self.load_p4_depot("//".into());
                }
                11 => {
                    let scope = self
                        .p4_snapshot
                        .as_ref()
                        .and_then(|s| s.info.get("Client stream"))
                        .map(|st| format!("{}/...", st.trim_end_matches('/')))
                        .unwrap_or_else(|| "...".into());
                    self.page = Page::Perforce;
                    self.preview_p4_sync(scope);
                }
                12 => {
                    self.page = Page::Perforce;
                    self.p4_tab = P4SubTab::Changes;
                    self.history_mode_local = true;
                    self.refresh_local_logs();
                }
                _ => {}
            }
        }
        if let Some(p) = pick_compare {
            self.scroll_to_selected = true;
            self.load_compare_diff(p);
        }
        if let Some(p) = pick_p4 {
            self.p4_scroll_to_selected = true;
            self.load_p4_diff(p);
        }
    }
}
