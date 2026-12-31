use super::*;

pub(super) fn render_p4_console_panel(app: &mut VersioningApp, ui: &mut egui::Ui) {
    let mut do_copy = false;
    let mut do_clear = false;
    let mut do_close = false;
    let mut do_stop = false;
    let mut retry_failed = false;

    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(6.0, 3.0);
        let (ir, _) = ui.allocate_exact_size(Vec2::splat(13.0), egui::Sense::hover());
        icons::paint(ui.painter(), ir, Icon::Terminal, theme::ACCENT);
        ui.label(RichText::new("Live Console").strong().size(11.0).color(theme::TEXT));
        if app.p4_write_busy {
            ui.add(egui::Spinner::new().size(11.0).color(theme::ACCENT));
            theme::badge(ui, "RUNNING", theme::ACCENT, theme::MODIFIED_BG);
        } else {
            theme::badge(ui, "IDLE", theme::MUTED, theme::BTN);
        }
        if let Some((_, ref fbatches, fidx)) = app.p4_failed_batches {
            if !app.p4_write_busy
                && ui
                    .add(
                        egui::Button::new(
                            RichText::new(format!("Retry Phase {}/{}", fidx + 1, fbatches.len()))
                                .size(10.0)
                                .color(theme::BG),
                        )
                        .fill(theme::WARN)
                        .corner_radius(egui::CornerRadius::same(4)),
                    )
                    .clicked()
            {
                retry_failed = true;
            }
        }
        if app.p4_write_busy
            && ui
                .add(
                    egui::Button::new(RichText::new("Stop").size(10.0).color(theme::ERROR))
                        .fill(theme::ERROR_BG)
                        .stroke(egui::Stroke::new(1.0_f32, theme::ERROR))
                        .corner_radius(egui::CornerRadius::same(4)),
                )
                .clicked()
        {
            do_stop = true;
        }
        ui.separator();
        ui.checkbox(&mut app.console_auto_scroll, RichText::new("Auto-scroll").size(10.0));
        if ui.small_button("Copy").clicked() {
            do_copy = true;
        }
        if ui.small_button("Clear").clicked() {
            do_clear = true;
        }
        if ui.small_button("×").on_hover_text("Close Live Console").clicked() {
            do_close = true;
        }
    });

    if let Some((bd, tb, fd, tf, byd, tby)) = app.p4_batch_progress {
        let pct = if tby > 0 {
            (byd as f32 / tby as f32).clamp(0.02, 1.0)
        } else if tb > 0 {
            (bd as f32 / tb as f32).clamp(0.02, 1.0)
        } else {
            0.05
        };
        let eta_info = if let Some(started) = app.p4_batch_started_at {
            let elapsed = started.elapsed().as_secs_f64();
            if elapsed > 0.5 && byd > 0 && tby > byd {
                let speed_bps = byd as f64 / elapsed;
                let rem = (tby - byd) as f64 / speed_bps.max(1.0);
                format!(
                    " • {:.1} MB/s • ETA {}",
                    speed_bps / (1024.0 * 1024.0),
                    crate::vcs_p4::format_eta_hm(rem)
                )
            } else {
                String::new()
            }
        } else {
            String::new()
        };
        let info = format!(
            "Phase {bd}/{tb} • {fd}/{tf} files • {} / {}{eta_info}",
            crate::vcs_p4::format_size_bytes(byd),
            crate::vcs_p4::format_size_bytes(tby)
        );
        workspace_shell::render_progress_bar(ui, pct, &info);
    }

    ui.separator();

    if retry_failed {
        if let Some((desc, batches, fidx)) = app.p4_failed_batches.take() {
            app.run_p4_batched_submit(desc, batches, fidx);
        }
    }
    if do_stop {
        app.p4_batch_cancel.store(true, Ordering::Relaxed);
        app.push_console_log(
            crate::app::ConsoleLogLevel::Warn,
            "Cancellation requested — stopping after the active command completes.",
        );
    }
    if do_copy {
        let txt: String = app
            .console_logs
            .iter()
            .map(|e| {
                let tag = match e.level {
                    crate::app::ConsoleLogLevel::Cmd => "CMD",
                    crate::app::ConsoleLogLevel::Info => "INFO",
                    crate::app::ConsoleLogLevel::Ok => "OK",
                    crate::app::ConsoleLogLevel::Warn => "WARN",
                    crate::app::ConsoleLogLevel::Err => "ERR",
                };
                format!("[{}] [{}] {}", e.time, tag, e.text)
            })
            .collect::<Vec<_>>()
            .join("\n");
        ui.ctx().copy_text(txt);
    }
    if do_clear {
        app.console_logs.clear();
    }
    if do_close {
        app.console_open = false;
    }

    ScrollArea::vertical()
        .id_salt("p4_live_console_scroll")
        .auto_shrink([false, false])
        .stick_to_bottom(app.console_auto_scroll)
        .show(ui, |ui| {
            if app.console_logs.is_empty() {
                ui.add(
                    egui::Label::new(
                        RichText::new("No logs yet. Realtime Perforce output (Dry-Run, Phases, Submit, Reconcile, Shelve, AI) will appear here.")
                            .monospace()
                            .size(10.5)
                            .color(theme::MUTED),
                    )
                    .wrap(),
                );
            } else {
                for entry in &app.console_logs {
                    let (tag, col) = match entry.level {
                        crate::app::ConsoleLogLevel::Cmd => ("CMD", theme::ACCENT),
                        crate::app::ConsoleLogLevel::Info => ("INFO", theme::TEXT),
                        crate::app::ConsoleLogLevel::Ok => ("OK", theme::ADDED),
                        crate::app::ConsoleLogLevel::Warn => ("WARN", theme::WARN),
                        crate::app::ConsoleLogLevel::Err => ("ERR", theme::ERROR),
                    };
                    ui.add(
                        egui::Label::new(
                            RichText::new(format!("[{}] [{tag}] {}", entry.time, entry.text))
                                .monospace()
                                .size(10.5)
                                .color(col),
                        )
                        .wrap(),
                    );
                }
            }
        });
}

#[allow(dead_code)]
pub(super) fn render_p4_console_drawer(app: &mut VersioningApp, ui: &mut egui::Ui, rect: egui::Rect) {
    let mut cui = ui.new_child(UiBuilder::new().max_rect(rect));
    cui.set_clip_rect(rect);
    cui.painter()
        .rect_filled(rect, egui::CornerRadius::ZERO, Color32::from_rgb(0x0b, 0x0d, 0x11));

    let hdr_h = 26.0;
    let hdr_rect = egui::Rect::from_min_max(
        rect.min,
        egui::Pos2::new(rect.max.x, (rect.min.y + hdr_h).min(rect.max.y)),
    );
    let mut hui = cui.new_child(UiBuilder::new().max_rect(hdr_rect));
    hui.painter()
        .rect_filled(hdr_rect, egui::CornerRadius::ZERO, Color32::from_rgb(0x14, 0x18, 0x20));
    hui.painter().line_segment(
        [hdr_rect.left_bottom(), hdr_rect.right_bottom()],
        egui::Stroke::new(1.0_f32, theme::BORDER),
    );

    let mut do_copy = false;
    let mut do_clear = false;
    let mut do_close = false;
    let mut do_stop = false;

    let inner_hdr = hdr_rect.shrink2(Vec2::new(10.0, 2.0));
    let mut ihui = hui.new_child(UiBuilder::new().max_rect(inner_hdr));
    ihui.horizontal_centered(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let (ir, _) = ui.allocate_exact_size(Vec2::splat(13.0), egui::Sense::hover());
        icons::paint(ui.painter(), ir, Icon::Terminal, theme::ACCENT);
        ui.label(RichText::new("Live Console").strong().size(11.0).color(theme::TEXT));
        if app.p4_write_busy {
            ui.add(egui::Spinner::new().size(11.0).color(theme::ACCENT));
            theme::badge(ui, "RUNNING", theme::ACCENT, theme::MODIFIED_BG);
        } else {
            theme::badge(ui, "IDLE", theme::MUTED, theme::BTN);
        }
        if let Some((bd, tb, fd, tf, byd, tby)) = app.p4_batch_progress {
            ui.separator();
            let eta_info = if let Some(started) = app.p4_batch_started_at {
                let elapsed = started.elapsed().as_secs_f64();
                if elapsed > 0.5 && byd > 0 && tby > byd {
                    let speed_bps = byd as f64 / elapsed;
                    let rem = (tby - byd) as f64 / speed_bps.max(1.0);
                    format!(
                        " • {:.1} MB/s • ETA {}",
                        speed_bps / (1024.0 * 1024.0),
                        crate::vcs_p4::format_eta_secs(rem)
                    )
                } else {
                    String::new()
                }
            } else {
                String::new()
            };
            ui.label(
                RichText::new(format!(
                    "Phase {bd}/{tb} • {fd}/{tf} files • {} / {}{eta_info}",
                    crate::vcs_p4::format_size_bytes(byd),
                    crate::vcs_p4::format_size_bytes(tby)
                ))
                .monospace()
                .size(10.0)
                .color(theme::WARN),
            );
            if app.p4_write_busy
                && ui
                    .add(
                        egui::Button::new(RichText::new("Stop").size(10.0).color(theme::ERROR))
                            .fill(theme::ERROR_BG)
                            .stroke(egui::Stroke::new(1.0_f32, theme::ERROR))
                            .corner_radius(egui::CornerRadius::same(4)),
                    )
                    .clicked()
            {
                do_stop = true;
            }
        }
        let mut open_resume_modal = false;
        let mut open_publish_modal = false;
        let mut discard_queue = false;
        if let Some(ref sq) = app.p4_saved_queue {
            if !app.p4_write_busy {
                if sq.next_phase_idx < sq.batches.len() {
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new(format!("Resume Phase {}/{}", sq.next_phase_idx + 1, sq.batches.len()))
                                    .size(10.0)
                                    .color(theme::BG),
                            )
                            .fill(theme::WARN)
                            .corner_radius(egui::CornerRadius::same(4)),
                        )
                        .on_hover_text("Review and confirm resuming the saved upload queue")
                        .clicked()
                    {
                        open_resume_modal = true;
                    }
                } else if sq.is_shelve && !sq.shelved_cls.is_empty() {
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new(format!("Publish Shelved ({})", sq.shelved_cls.len()))
                                    .size(10.0)
                                    .color(Color32::WHITE),
                            )
                            .fill(Color32::from_rgb(0x25, 0x63, 0xeb))
                            .corner_radius(egui::CornerRadius::same(4)),
                        )
                        .on_hover_text("Review and confirm publishing all shelved draft CLs to the depot (`p4 submit -e`)")
                        .clicked()
                    {
                        open_publish_modal = true;
                    }
                }
                if ui
                    .small_button("Discard")
                    .on_hover_text("Remove the saved local upload queue (does not affect Perforce server)")
                    .clicked()
                {
                    discard_queue = true;
                }
            }
        }
        if open_resume_modal {
            app.p4_queue_confirm_checked = false;
            app.p4_confirm = Some(P4ConfirmAction::ResumeQueue);
        }
        if open_publish_modal {
            app.p4_queue_confirm_checked = false;
            app.p4_confirm = Some(P4ConfirmAction::PublishShelved);
        }
        if discard_queue {
            app.p4_saved_queue = None;
            crate::app::clear_upload_queue();
        }
        let mut retry_failed = false;
        if let Some((_, ref fbatches, fidx)) = app.p4_failed_batches {
            if !app.p4_write_busy
                && ui
                    .add(
                        egui::Button::new(
                            RichText::new(format!("Retry From Phase {}/{}", fidx + 1, fbatches.len()))
                                .size(10.0)
                                .color(theme::BG),
                        )
                        .fill(theme::WARN)
                        .corner_radius(egui::CornerRadius::same(4)),
                    )
                    .clicked()
            {
                retry_failed = true;
            }
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 5.0;
            if ui.small_button("×").on_hover_text("Close Live Console").clicked() {
                do_close = true;
            }
            if ui.small_button("Clear").clicked() {
                do_clear = true;
            }
            if ui.small_button("Copy").clicked() {
                do_copy = true;
            }
            ui.checkbox(&mut app.console_auto_scroll, RichText::new("Auto").size(10.0));
        });
        if retry_failed {
            if let Some((desc, batches, fidx)) = app.p4_failed_batches.take() {
                app.run_p4_batched_submit(desc, batches, fidx);
            }
        }
    });

    if do_stop {
        app.p4_batch_cancel.store(true, Ordering::Relaxed);
        app.push_console_log(
            crate::app::ConsoleLogLevel::Warn,
            "Cancellation requested — stopping after the active command completes.",
        );
    }
    if do_copy {
        let txt: String = app
            .console_logs
            .iter()
            .map(|e| {
                let tag = match e.level {
                    crate::app::ConsoleLogLevel::Cmd => "CMD",
                    crate::app::ConsoleLogLevel::Info => "INFO",
                    crate::app::ConsoleLogLevel::Ok => "OK",
                    crate::app::ConsoleLogLevel::Warn => "WARN",
                    crate::app::ConsoleLogLevel::Err => "ERR",
                };
                format!("[{}] [{}] {}", e.time, tag, e.text)
            })
            .collect::<Vec<_>>()
            .join("\n");
        ui.ctx().copy_text(txt);
    }
    if do_clear {
        app.console_logs.clear();
    }
    if do_close {
        app.console_open = false;
    }

    let body_rect = egui::Rect::from_min_max(
        egui::Pos2::new(rect.min.x + 8.0, hdr_rect.max.y + 4.0),
        egui::Pos2::new(rect.max.x - 8.0, rect.max.y - 4.0),
    );
    let mut bui = cui.new_child(UiBuilder::new().max_rect(body_rect));
    ScrollArea::vertical()
        .id_salt("p4_live_console_scroll")
        .auto_shrink([false, false])
        .stick_to_bottom(app.console_auto_scroll)
        .show(&mut bui, |ui| {
            if app.console_logs.is_empty() {
                ui.label(
                    RichText::new("No logs yet. Realtime Perforce output (Dry-Run, Phases, Submit, Reconcile, Shelve, AI) will appear here.")
                        .monospace()
                        .size(10.5)
                        .color(theme::MUTED),
                );
            } else {
                for entry in &app.console_logs {
                    let (tag, col) = match entry.level {
                        crate::app::ConsoleLogLevel::Cmd => ("CMD", theme::ACCENT),
                        crate::app::ConsoleLogLevel::Info => ("INFO", theme::TEXT),
                        crate::app::ConsoleLogLevel::Ok => ("OK", theme::ADDED),
                        crate::app::ConsoleLogLevel::Warn => ("WARN", theme::WARN),
                        crate::app::ConsoleLogLevel::Err => ("ERR", theme::ERROR),
                    };
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        ui.label(RichText::new(&entry.time).monospace().size(10.0).color(theme::MUTED));
                        ui.label(RichText::new(format!("[{tag}]")).monospace().strong().size(10.0).color(col));
                        ui.label(RichText::new(&entry.text).monospace().size(10.5).color(col));
                    });
                }
            }
        });
}

