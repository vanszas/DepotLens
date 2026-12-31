use eframe::egui::{self, Color32, RichText, ScrollArea, Vec2};
use std::collections::HashMap;
use std::path::PathBuf;

use crate::theme;
use crate::ui::icons::{self, Icon};
use crate::vcs_p4::{format_size_bytes, StorageFolderStat};
use super::{fmt_compact, render_progress_bar};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]

pub enum StorageMode {
    P4Upload,
    CompareAB,
}

#[derive(Default)]
pub struct StoragePaneOutcome {
    pub drill_into: Option<PathBuf>,
    pub drill_root: bool,
    pub do_refresh: bool,
    pub open_file_diff: Option<String>,
    pub review_folder: Option<String>,
    pub explain_path: Option<(String, bool)>,
    pub add_ignore_rule: Option<String>,
    pub checkout_file: Option<String>,
    pub edit_inline_file: Option<PathBuf>,
}

#[allow(clippy::too_many_arguments)]
pub fn render_storage_pane(
    bui: &mut egui::Ui,
    id_salt: &str,
    ws_root: &str,
    active_dir: Option<&PathBuf>,
    source_slice: &[StorageFolderStat],
    storage_filter: &mut u8,
    is_busy: bool,
    changed_dir_counts: &HashMap<String, usize>,
    mode: StorageMode,
    progress: Option<(usize, usize, f32)>,
) -> StoragePaneOutcome {
    let mut out = StoragePaneOutcome::default();
    let ws_path = PathBuf::from(ws_root);
    let active_rel = active_dir.map(|d| {
        d.strip_prefix(&ws_path)
            .map(|r| r.to_string_lossy().replace('\\', "/"))
            .unwrap_or_else(|_| d.to_string_lossy().replace('\\', "/"))
    });

    if active_dir.is_some()
        && !bui.ctx().wants_keyboard_input()
        && bui.input(|i| i.key_pressed(egui::Key::Backspace))
    {
        if let Some(d) = active_dir {
            if let Some(par) = d.parent() {
                let par_s = par.to_string_lossy().trim_end_matches(&['\\', '/'][..]).to_string();
                let ws_s = ws_root.trim_end_matches(&['\\', '/'][..]);
                if par_s.eq_ignore_ascii_case(ws_s) {
                    out.drill_root = true;
                } else {
                    out.drill_into = Some(par.to_path_buf());
                }
            } else {
                out.drill_root = true;
            }
        }
    }

    let all_bytes: u64 = source_slice.iter().map(|s| s.size_bytes).sum();
    let total_left: u64 = source_slice.iter().map(|s| s.left_size_bytes.unwrap_or(0)).sum();
    let total_upload: u64 = source_slice.iter().map(|s| s.upload_bytes).sum();
    let total_ignored: u64 = source_slice.iter().map(|s| s.ignored_bytes).sum();
    let all_cnt = source_slice.len();
    let upload_cnt = source_slice.iter().filter(|s| s.upload_bytes > 0).count();
    let ignored_cnt = source_slice.iter().filter(|s| s.ignored_bytes > 0).count();
    let grew_cnt = source_slice
        .iter()
        .filter(|s| {
            let l = s.left_size_bytes.unwrap_or(0);
            l > 0 && s.size_bytes > l
        })
        .count();
    let shrank_cnt = source_slice
        .iter()
        .filter(|s| {
            let l = s.left_size_bytes.unwrap_or(0);
            s.size_bytes > 0 && s.size_bytes < l
        })
        .count();
    let only_cnt = source_slice
        .iter()
        .filter(|s| {
            let l = s.left_size_bytes.unwrap_or(0);
            l == 0 || s.size_bytes == 0
        })
        .count();
    let denom = all_bytes.max(1);
    let max_abs_delta = source_slice
        .iter()
        .map(|s| s.size_bytes.abs_diff(s.left_size_bytes.unwrap_or(0)))
        .max()
        .unwrap_or(1)
        .max(1);

    let filtered: Vec<&StorageFolderStat> = source_slice
        .iter()
        .filter(|s| match (mode, *storage_filter) {
            (StorageMode::P4Upload, 1) => s.upload_bytes > 0,
            (StorageMode::P4Upload, 2) => s.ignored_bytes > 0,
            (StorageMode::CompareAB, 1) => {
                let l = s.left_size_bytes.unwrap_or(0);
                l > 0 && s.size_bytes > l
            }
            (StorageMode::CompareAB, 2) => {
                let l = s.left_size_bytes.unwrap_or(0);
                s.size_bytes > 0 && s.size_bytes < l
            }
            (StorageMode::CompareAB, 3) => {
                let l = s.left_size_bytes.unwrap_or(0);
                l == 0 || s.size_bytes == 0
            }
            _ => true,
        })
        .collect();

    egui::Frame::new()
        .fill(theme::SIDEBAR)
        .inner_margin(egui::Margin::symmetric(8, 6))
        .show(bui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    if is_busy {
                        ui.add(egui::Spinner::new().size(13.0).color(theme::ACCENT));
                    } else if icons::button(ui, Icon::Refresh, Vec2::splat(20.0), false, false, "Rescan folder sizes").clicked() {
                        out.do_refresh = true;
                    }
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        if mode == StorageMode::CompareAB {
                            ui.label(
                                RichText::new(format!(
                                    "A {} → B {}",
                                    format_size_bytes(total_left),
                                    format_size_bytes(all_bytes)
                                ))
                                .monospace()
                                .strong()
                                .size(11.0)
                                .color(theme::TEXT),
                            );
                        } else {
                            ui.label(
                                RichText::new(format_size_bytes(all_bytes))
                                    .monospace()
                                    .strong()
                                    .size(12.0)
                                    .color(theme::TEXT),
                            );
                        }
                    });
                });
            });
            ui.add_space(2.0);
            if mode == StorageMode::CompareAB {
                let (dtxt, dcol) = if all_bytes > total_left {
                    (format!("▲ +{}", format_size_bytes(all_bytes - total_left)), theme::WARN)
                } else if total_left > all_bytes {
                    (format!("▼ -{}", format_size_bytes(total_left - all_bytes)), theme::ADDED)
                } else {
                    ("= 0 B".to_string(), theme::MUTED)
                };
                ui.label(RichText::new(format!("Delta: {dtxt}")).monospace().strong().size(10.5).color(dcol));
                ui.add_space(4.0);
                let bw = ui.available_width().max(60.0);
                let (bar_r, _) = ui.allocate_exact_size(Vec2::new(bw, 5.0), egui::Sense::hover());
                ui.painter().rect_filled(bar_r, egui::CornerRadius::same(2), theme::PANEL);
                let tot_ab = (total_left + all_bytes).max(1) as f32;
                let lw = (bw * (total_left as f32 / tot_ab)).clamp(0.0, bw);
                if lw > 0.5 {
                    ui.painter().rect_filled(
                        egui::Rect::from_min_size(bar_r.min, Vec2::new(lw, 5.0)),
                        egui::CornerRadius::same(2),
                        theme::ACCENT,
                    );
                }
                let rw = (bw - lw).max(0.0);
                if rw > 0.5 {
                    ui.painter().rect_filled(
                        egui::Rect::from_min_size(egui::Pos2::new(bar_r.min.x + lw, bar_r.min.y), Vec2::new(rw, 5.0)),
                        egui::CornerRadius::same(2),
                        if all_bytes > total_left { theme::WARN } else { theme::ADDED },
                    );
                }
                ui.add_space(5.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(4.0, 3.0);
                    for (m, label, col) in [
                        (0u8, format!("All {all_cnt}"), theme::ACCENT),
                        (1u8, format!("▲ +{grew_cnt}"), theme::WARN),
                        (2u8, format!("▼ -{shrank_cnt}"), theme::ADDED),
                        (3u8, format!("Only {only_cnt}"), theme::MODIFIED),
                    ] {
                        let act = *storage_filter == m;
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new(label)
                                        .monospace()
                                        .size(10.0)
                                        .color(if act { col } else { theme::MUTED }),
                                )
                                .fill(if act {
                                    Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 36)
                                } else {
                                    theme::PANEL
                                })
                                .stroke(egui::Stroke::new(1.0_f32, if act { col } else { theme::BORDER }))
                                .corner_radius(egui::CornerRadius::same(4))
                                .min_size(Vec2::new(0.0, 20.0)),
                            )
                            .clicked()
                        {
                            *storage_filter = m;
                        }
                    }
                });
            } else {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    ui.label(
                        RichText::new(format!("↑ P4 {}", format_size_bytes(total_upload)))
                            .monospace()
                            .size(10.0)
                            .color(theme::ADDED),
                    )
                    .on_hover_text("Pure upload size (excluding .p4ignore paths)");
                    ui.label(
                        RichText::new(format!("⊘ Ign {}", format_size_bytes(total_ignored)))
                            .monospace()
                            .size(10.0)
                            .color(theme::WARN),
                    )
                    .on_hover_text("Size excluded by .p4ignore rules");
                });
                ui.add_space(4.0);
                let bw = ui.available_width().max(60.0);
                let (bar_r, _) = ui.allocate_exact_size(Vec2::new(bw, 5.0), egui::Sense::hover());
                ui.painter().rect_filled(bar_r, egui::CornerRadius::same(2), theme::PANEL);
                if all_bytes > 0 {
                    let up_w = (bw * (total_upload as f32 / all_bytes as f32)).clamp(0.0, bw);
                    if up_w > 0.5 {
                        ui.painter().rect_filled(
                            egui::Rect::from_min_size(bar_r.min, Vec2::new(up_w, 5.0)),
                            egui::CornerRadius::same(2),
                            theme::ADDED,
                        );
                    }
                    let ig_w = (bw - up_w).max(0.0);
                    if ig_w > 0.5 && total_ignored > 0 {
                        ui.painter().rect_filled(
                            egui::Rect::from_min_size(egui::Pos2::new(bar_r.min.x + up_w, bar_r.min.y), Vec2::new(ig_w, 5.0)),
                            egui::CornerRadius::same(2),
                            theme::WARN,
                        );
                    }
                }
                ui.add_space(5.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    for (m, label, col) in [
                        (0u8, format!("All {all_cnt}"), theme::ACCENT),
                        (1u8, format!("P4 Up {upload_cnt}"), theme::ADDED),
                        (2u8, format!("Ignored {ignored_cnt}"), theme::WARN),
                    ] {
                        let act = *storage_filter == m;
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new(label)
                                        .monospace()
                                        .size(10.0)
                                        .color(if act { col } else { theme::MUTED }),
                                )
                                .fill(if act {
                                    Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 36)
                                } else {
                                    theme::PANEL
                                })
                                .stroke(egui::Stroke::new(1.0_f32, if act { col } else { theme::BORDER }))
                                .corner_radius(egui::CornerRadius::same(4))
                                .min_size(Vec2::new(0.0, 20.0)),
                            )
                            .clicked()
                        {
                            *storage_filter = m;
                        }
                    }
                });
            }
            if let Some(d) = active_dir {
                ui.add_space(5.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    if icons::button(ui, Icon::Up, Vec2::splat(20.0), false, false, "Naik ke parent (Backspace)").clicked() {
                        if let Some(par) = d.parent() {
                            let par_s = par.to_string_lossy().trim_end_matches(&['\\', '/'][..]).to_string();
                            let ws_s = ws_root.trim_end_matches(&['\\', '/'][..]);
                            if par_s.eq_ignore_ascii_case(ws_s) {
                                out.drill_root = true;
                            } else {
                                out.drill_into = Some(par.to_path_buf());
                            }
                        } else {
                            out.drill_root = true;
                        }
                    }
                    if ui
                        .add(
                            egui::Button::new(RichText::new("Root").monospace().size(10.0).color(theme::ACCENT))
                                .fill(Color32::TRANSPARENT),
                        )
                        .clicked()
                    {
                        out.drill_root = true;
                    }
                    if let Some(ref rel) = active_rel {
                        ui.add(
                            egui::Label::new(
                                RichText::new(format!("› {rel}")).monospace().size(10.0).color(theme::TEXT),
                            )
                            .truncate(),
                        )
                        .on_hover_text(rel);
                    }
                });
            }
        });

    bui.separator();

    if is_busy {
        if let Some((done, total, elapsed)) = progress {
            let pct_f = if total > 0 {
                (done as f32 / total as f32).clamp(0.05, 1.0)
            } else {
                0.08
            };
            let pct_i = (pct_f * 100.0).round() as u32;
            render_progress_bar(bui, pct_f, &format!("{pct_i}% ({done}/{total}) • {elapsed:.1}s"));
            bui.ctx().request_repaint();
        }
    }

    if filtered.is_empty() {
        bui.centered_and_justified(|ui| {
            ui.label(
                RichText::new(if is_busy {
                    "Scanning folder..."
                } else {
                    "No folders — click Refresh"
                })
                .size(11.5)
                .color(theme::MUTED),
            );
        });
        return out;
    }

    let row_h = 38.0;
    bui.spacing_mut().item_spacing.y = 0.0;
    ScrollArea::vertical()
        .id_salt(id_salt)
        .auto_shrink([false, false])
        .show_rows(bui, row_h, filtered.len(), |ui, range| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for idx in range {
                let st = filtered[idx];
                let (rrect, resp) = ui.allocate_exact_size(
                    Vec2::new(ui.available_width(), row_h),
                    egui::Sense::click(),
                );
                if resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    ui.painter().rect_filled(rrect, egui::CornerRadius::ZERO, Color32::from_rgb(0x18, 0x1E, 0x26));
                }
                ui.painter().line_segment(
                    [
                        egui::Pos2::new(rrect.left(), rrect.bottom() - 0.5),
                        egui::Pos2::new(rrect.right(), rrect.bottom() - 0.5),
                    ],
                    egui::Stroke::new(0.5_f32, theme::BORDER),
                );

                let lb = st.left_size_bytes.unwrap_or(0);
                let rb = st.size_bytes;
                let abs_d = rb.abs_diff(lb);

                if mode == StorageMode::CompareAB {
                    let stripe_col = if lb == 0 {
                        theme::ADDED
                    } else if rb == 0 {
                        theme::ERROR
                    } else if rb > lb {
                        theme::WARN
                    } else if rb < lb {
                        theme::ACCENT
                    } else {
                        Color32::TRANSPARENT
                    };
                    if stripe_col != Color32::TRANSPARENT {
                        ui.painter().rect_filled(
                            egui::Rect::from_min_size(rrect.min, Vec2::new(3.0, rrect.height())),
                            egui::CornerRadius::ZERO,
                            stripe_col,
                        );
                    }
                    let dw = (rrect.width() * (abs_d as f32 / max_abs_delta as f32)).min(rrect.width());
                    if dw > 0.5 {
                        ui.painter().rect_filled(
                            egui::Rect::from_min_size(egui::Pos2::new(rrect.left(), rrect.bottom() - 2.0), Vec2::new(dw, 2.0)),
                            egui::CornerRadius::ZERO,
                            stripe_col,
                        );
                    }
                } else {
                    let up_w = (rrect.width() * (st.upload_bytes as f32 / denom as f32)).min(rrect.width());
                    let ig_w = (rrect.width() * (st.ignored_bytes as f32 / denom as f32)).min((rrect.width() - up_w).max(0.0));
                    if up_w > 0.5 {
                        ui.painter().rect_filled(
                            egui::Rect::from_min_size(egui::Pos2::new(rrect.left(), rrect.bottom() - 2.0), Vec2::new(up_w, 2.0)),
                            egui::CornerRadius::ZERO,
                            theme::ADDED,
                        );
                    }
                    if ig_w > 0.5 {
                        ui.painter().rect_filled(
                            egui::Rect::from_min_size(egui::Pos2::new(rrect.left() + up_w, rrect.bottom() - 2.0), Vec2::new(ig_w, 2.0)),
                            egui::CornerRadius::ZERO,
                            theme::WARN,
                        );
                    }
                }

                let icon_r = egui::Rect::from_center_size(
                    egui::Pos2::new(rrect.left() + 14.0, rrect.top() + 13.0),
                    Vec2::splat(13.0),
                );
                let (ic, ic_col) = if st.is_file {
                    (Icon::Code, theme::MUTED)
                } else if st.is_build_temp {
                    (Icon::FolderOpen, theme::WARN)
                } else {
                    (Icon::FolderOpen, theme::ACCENT)
                };
                icons::paint(ui.painter(), icon_r, ic, ic_col);

                let disp_name = if let Some(ref rel) = active_rel {
                    let pref = format!("{rel}/");
                    st.name.strip_prefix(&pref).unwrap_or(&st.name)
                } else {
                    &st.name
                };
                let name_clip = egui::Rect::from_min_max(
                    egui::Pos2::new(rrect.left() + 26.0, rrect.top()),
                    egui::Pos2::new((rrect.right() - 78.0).max(rrect.left() + 60.0), rrect.bottom()),
                );
                let np = ui.painter().with_clip_rect(name_clip);
                np.text(
                    egui::Pos2::new(name_clip.left(), rrect.top() + 12.0),
                    egui::Align2::LEFT_CENTER,
                    disp_name,
                    egui::FontId::proportional(11.5),
                    if st.is_build_temp { theme::WARN } else { theme::TEXT },
                );

                let chg = if st.is_file {
                    0
                } else {
                    changed_dir_counts
                        .get(&st.name.to_ascii_lowercase())
                        .copied()
                        .unwrap_or(0)
                };
                let (sub_txt, top_txt, top_col, bot_txt, bot_col, tip) = if mode == StorageMode::CompareAB {
                    let sub = if chg > 0 {
                        format!("A {} → B {} • Δ {}", format_size_bytes(lb), format_size_bytes(rb), fmt_compact(chg))
                    } else {
                        format!("A {} → B {}", format_size_bytes(lb), format_size_bytes(rb))
                    };
                    let (dt, dc, pct_s) = if lb == 0 {
                        (format!("+{}", format_size_bytes(rb)), theme::ADDED, "ONLY B".to_string())
                    } else if rb == 0 {
                        (format!("-{}", format_size_bytes(lb)), theme::ERROR, "ONLY A".to_string())
                    } else if rb > lb {
                        let pct = ((rb - lb) as f64 / lb as f64) * 100.0;
                        (format!("▲ +{}", format_size_bytes(rb - lb)), theme::WARN, format!("+{pct:.0}%"))
                    } else if rb < lb {
                        let pct = ((lb - rb) as f64 / lb as f64) * 100.0;
                        (format!("▼ -{}", format_size_bytes(lb - rb)), theme::ADDED, format!("-{pct:.0}%"))
                    } else {
                        ("= same".to_string(), theme::MUTED, "0%".to_string())
                    };
                    let t = format!(
                        "{}\nA: {} ({} files)\nB: {} ({} files)\nDelta: {dt} ({pct_s})",
                        st.name,
                        format_size_bytes(lb),
                        st.left_file_count,
                        format_size_bytes(rb),
                        st.file_count,
                    );
                    (sub, dt, dc, pct_s, dc, t)
                } else {
                    let sub = if chg > 0 {
                        format!("{}f • Δ {}", fmt_compact(st.file_count), fmt_compact(chg))
                    } else {
                        format!("{}f", fmt_compact(st.file_count))
                    };
                    let (tt, tc) = if st.upload_bytes > 0 {
                        (
                            format!("↑ {}", format_size_bytes(st.upload_bytes)),
                            if st.upload_bytes >= 10 * 1024 * 1024 * 1024 {
                                theme::WARN
                            } else {
                                theme::ADDED
                            },
                        )
                    } else {
                        ("Ignored".to_string(), theme::WARN)
                    };
                    let bt = if st.ignored_bytes > 0 && st.upload_bytes > 0 {
                        format!("⊘ {}", format_size_bytes(st.ignored_bytes))
                    } else {
                        format_size_bytes(st.size_bytes)
                    };
                    let t = format!(
                        "{}\nTotal: {} ({} files)\nPure P4 Upload: {}\nIgnored (.p4ignore): {}",
                        st.name,
                        format_size_bytes(st.size_bytes),
                        st.file_count,
                        format_size_bytes(st.upload_bytes),
                        format_size_bytes(st.ignored_bytes),
                    );
                    (sub, tt, tc, bt, theme::MUTED, t)
                };
                np.text(
                    egui::Pos2::new(name_clip.left(), rrect.top() + 27.0),
                    egui::Align2::LEFT_CENTER,
                    sub_txt,
                    egui::FontId::monospace(9.5),
                    if chg > 0 { theme::ACCENT } else { theme::MUTED },
                );
                ui.painter().text(
                    egui::Pos2::new(rrect.right() - 8.0, rrect.top() + 12.0),
                    egui::Align2::RIGHT_CENTER,
                    top_txt,
                    egui::FontId::monospace(10.0),
                    top_col,
                );
                ui.painter().text(
                    egui::Pos2::new(rrect.right() - 8.0, rrect.top() + 27.0),
                    egui::Align2::RIGHT_CENTER,
                    bot_txt,
                    egui::FontId::monospace(9.5),
                    bot_col,
                );

                let p_clone = st.path.clone();
                let p_str = p_clone.to_string_lossy().to_string();
                let name_cm = st.name.clone();
                let is_file = st.is_file;
                let resp = resp.on_hover_text(tip);
                if resp.clicked() {
                    if is_file {
                        out.open_file_diff = Some(p_str.clone());
                    } else {
                        out.drill_into = Some(p_clone.clone());
                    }
                }
                resp.context_menu(|ui| {
                    if is_file {
                        if ui.button("Open Diff").clicked() {
                            out.open_file_diff = Some(p_str.clone());
                            ui.close_menu();
                        }
                        if ui.button("Edit Inline").clicked() {
                            out.edit_inline_file = Some(p_clone.clone());
                            ui.close_menu();
                        }
                        if matches!(mode, StorageMode::P4Upload) && ui.button("Checkout (p4 edit)").clicked() {
                            out.checkout_file = Some(p_str.clone());
                            ui.close_menu();
                        }
                    } else if ui.button("Review Code in Folder").clicked() {
                        out.review_folder = Some(name_cm.clone());
                        ui.close_menu();
                    }
                    if ui.button("Open in Explorer").clicked() {
                        let _ = std::process::Command::new("explorer").arg(&p_clone).spawn();
                        ui.close_menu();
                    }
                    let rel_cm = p_clone
                        .strip_prefix(std::path::Path::new(ws_root))
                        .unwrap_or(&p_clone)
                        .to_string_lossy()
                        .replace('\\', "/");
                    if ui.button("Why ignored / tracked?").clicked() {
                        out.explain_path = Some((rel_cm.clone(), !is_file));
                        ui.close_menu();
                    }
                    if ui.button("Add to .p4ignore").clicked() {
                        out.add_ignore_rule = Some(if is_file {
                            rel_cm
                        } else {
                            format!("{}/", rel_cm.trim_end_matches('/'))
                        });
                        ui.close_menu();
                    }
                    if ui.button("Copy Path").clicked() {
                        ui.ctx().copy_text(p_str.clone());
                        ui.close_menu();
                    }
                });
            }
        });
    out
}

