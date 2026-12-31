use super::*;

pub(super) fn render_p4_confirm_modal(app: &mut VersioningApp, ctx: &egui::Context) {
    let Some(action) = app.p4_confirm.clone() else {
        return;
    };
    let mut close = false;
    let mut run_revert: Option<(String, bool)> = None;
    let mut run_sync: Option<String> = None;
    let mut run_reconcile: Option<String> = None;
    let mut run_submit_batches: Option<Vec<crate::vcs_p4::UploadBatch>> = None;
    let mut run_shelve_batches: Option<Vec<crate::vcs_p4::UploadBatch>> = None;
    let mut run_shelve_files: Option<Vec<String>> = None;
    let mut run_revert_blocked: Option<Vec<String>> = None;
    let mut run_revert_unchanged = false;
    let mut run_force_edit: Option<String> = None;
    let mut run_unshelve: Option<String> = None;
    let mut run_new_cl: Option<String> = None;
    let mut run_resolve: Option<(String, String)> = None;

    let is_submit = matches!(action, P4ConfirmAction::Submit);
    let is_submit = matches!(action, P4ConfirmAction::Submit);
    if is_submit {
        // Trigger live auto-benchmark on open and every 60s (never spam p4 while dragging)
        let should_bench = !app.p4_benchmark_busy
            && app
                .p4_benchmark_last
                .map(|t| t.elapsed() >= std::time::Duration::from_secs(60))
                .unwrap_or(true);
        if should_bench {
            app.run_p4_network_benchmark();
        }
        if app.p4_benchmark_busy || app.p4_preview_loading || app.p4_diff_busy {
            ctx.request_repaint_after(std::time::Duration::from_millis(120));
        }
    }

    let win_title = if is_submit {
        "Upload Review & Dry-Run"
    } else {
        "Perforce Confirmation"
    };
    let default_w = if is_submit { 780.0 } else { 520.0 };
    let sr = ctx.screen_rect();
    let default_pos = egui::Pos2::new(
        (sr.center().x - default_w * 0.5).max(16.0),
        (sr.top() + 56.0).max(16.0),
    );

    if is_submit {
        upload_review::render_p4_upload_review_viewport(app, ctx, &mut close, &mut run_submit_batches, &mut run_shelve_batches);
    } else {
        egui::Window::new(win_title)
            .id(egui::Id::new("p4_confirm_modal_window"))
            .collapsible(false)
            .resizable(true)
            .movable(true)
            .default_pos(default_pos)
            .default_width(default_w)
            .min_width(480.0)
            .show(ctx, |ui| {
            match action {
                P4ConfirmAction::ResumeQueue => {
                    if let Some(q) = app.p4_saved_queue.clone() {
                        let rem = q.batches.len().saturating_sub(q.next_phase_idx);
                        let mode_lbl = if q.is_shelve { "Shelve Draft" } else { "Direct Submit" };
                        theme::badge(ui, "SERVER UPLOAD WARNING", theme::WARN, Color32::from_rgba_unmultiplied(251, 191, 36, 36));
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(format!(
                                "Resume {mode_lbl} from Phase {}/{} ({rem} phase(s) remaining)?",
                                q.next_phase_idx + 1,
                                q.batches.len()
                            ))
                            .strong()
                            .color(theme::TEXT),
                        );
                        ui.label(RichText::new(format!("Description: {}", q.description)).size(10.5).color(theme::MUTED));
                        ui.add_space(6.0);
                        ui.checkbox(
                            &mut app.p4_queue_confirm_checked,
                            "I confirm resuming this upload to the Perforce server",
                        );
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            if ui.button("Cancel").clicked() {
                                close = true;
                            }
                            if ui
                                .add_enabled(app.p4_queue_confirm_checked && app.p4_dev_mode, egui::Button::new("Confirm Resume"))
                                .clicked()
                            {
                                if q.is_shelve {
                                    app.run_p4_batched_shelve(q.description, q.batches, q.next_phase_idx, q.shelved_cls);
                                } else {
                                    app.run_p4_batched_submit(q.description, q.batches, q.next_phase_idx);
                                }
                                close = true;
                            }
                        });
                    } else {
                        close = true;
                    }
                }
                P4ConfirmAction::PublishShelved => {
                    if let Some(q) = app.p4_saved_queue.clone() {
                        theme::badge(ui, "PUBLISH TO DEPOT WARNING", theme::ERROR, theme::ERROR_BG);
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(format!(
                                "Publish {} shelved draft CL(s) LIVE to the Perforce depot (`p4 submit -e`)?",
                                q.shelved_cls.len()
                            ))
                            .strong()
                            .color(theme::WARN),
                        );
                        ui.label(
                            RichText::new(format!("CLs: {}", q.shelved_cls.join(", ")))
                                .monospace()
                                .size(10.5)
                                .color(theme::ACCENT),
                        );
                        ui.label(
                            RichText::new("Once published, all teammates will receive these changes when they run `p4 sync`.")
                                .size(10.5)
                                .color(theme::MUTED),
                        );
                        ui.add_space(6.0);
                        ui.checkbox(
                            &mut app.p4_queue_confirm_checked,
                            "I confirm publishing these shelved CLs live to the depot",
                        );
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            if ui.button("Cancel").clicked() {
                                close = true;
                            }
                            if ui
                                .add_enabled(app.p4_queue_confirm_checked && app.p4_dev_mode, egui::Button::new("Confirm Publish Live"))
                                .clicked()
                            {
                                app.run_p4_publish_shelved(q.shelved_cls);
                                close = true;
                            }
                        });
                    } else {
                        close = true;
                    }
                }
                P4ConfirmAction::Revert { path, unchanged_only } => {
                    ui.label(
                        RichText::new(if unchanged_only {
                            format!("Revert unchanged files in {path}?")
                        } else {
                            format!("Revert ALL local changes in {path}?")
                        })
                        .strong()
                        .color(theme::WARN),
                    );
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if ui.button("Cancel").clicked() {
                            close = true;
                        }
                        if ui.button("Confirm Revert").clicked() {
                            run_revert = Some((path, unchanged_only));
                            close = true;
                        }
                    });
                }
                P4ConfirmAction::SyncApply { scope, preview_lines } => {
                    let opened_cnt = app.p4_snapshot.as_ref().map(|s| s.opened.len()).unwrap_or(0);
                    let changed_cnt = app.p4_status_lines.len();
                    let has_local_changes = opened_cnt > 0 || changed_cnt > 0;
                    let needs_confirm = has_local_changes || app.p4_sync_force_flag;

                    ui.label(
                        RichText::new(format!("GET LATEST (p4 sync): {} file(s)", preview_lines.len()))
                            .strong()
                            .color(theme::ACCENT),
                    );
                    ui.label(RichText::new(format!("Scope: {scope}")).monospace().size(10.0).color(theme::MUTED));
                    ui.add_space(4.0);
                    ScrollArea::vertical().max_height(200.0).show(ui, |ui| {
                        for line in preview_lines.iter().take(200) {
                            ui.label(RichText::new(line).monospace().size(10.5));
                        }
                    });
                    ui.add_space(6.0);
                    ui.checkbox(
                        &mut app.p4_sync_force_flag,
                        "Force overwrite local files (p4 sync -f)",
                    );
                    if needs_confirm {
                        ui.add_space(6.0);
                        let (badge_txt, col, bg, msg) = if app.p4_sync_force_flag {
                            (
                                "DESTRUCTIVE FORCE SYNC WARNING",
                                theme::ERROR,
                                theme::ERROR_BG,
                                format!("Force sync (-f) WILL OVERWRITE local edits in this scope ({opened_cnt} opened, {changed_cnt} local changed)."),
                            )
                        } else {
                            (
                                "LOCAL CHANGES WARNING",
                                theme::WARN,
                                theme::WARN_BG,
                                format!("You have local changes ({opened_cnt} opened, {changed_cnt} local changed). Get Latest may trigger merge conflicts."),
                            )
                        };
                        egui::Frame::new()
                            .fill(bg)
                            .stroke(egui::Stroke::new(1.0_f32, col))
                            .corner_radius(egui::CornerRadius::same(6))
                            .inner_margin(egui::Margin::symmetric(10, 8))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                theme::badge(ui, badge_txt, col, bg);
                                ui.add_space(4.0);
                                ui.label(RichText::new(msg).size(10.5).color(col));
                                ui.add_space(4.0);
                                ui.checkbox(
                                    &mut app.p4_queue_confirm_checked,
                                    "I understand I have local changes and want to proceed with Get Latest",
                                );
                            });
                    }
                    ui.add_space(6.0);
                    let can_sync = app.p4_dev_mode && (!needs_confirm || app.p4_queue_confirm_checked);
                    ui.horizontal(|ui| {
                        if ui.button("Cancel").clicked() {
                            app.p4_sync_force_flag = false;
                            app.p4_queue_confirm_checked = false;
                            close = true;
                        }
                        if ui
                            .add_enabled(can_sync, egui::Button::new("Get Latest Now"))
                            .on_disabled_hover_text(if !app.p4_dev_mode {
                                "Switch to Write mode to execute p4 sync."
                            } else {
                                "Check the warning confirmation box above to proceed."
                            })
                            .clicked()
                        {
                            run_sync = Some(scope);
                            close = true;
                        }
                    });
                }
                P4ConfirmAction::SwitchStream { stream } => {
                    theme::badge(ui, "SERVER STREAM SWITCH WARNING", theme::WARN, theme::WARN_BG);
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(format!("Switch active workspace stream to {stream}?"))
                            .strong()
                            .color(theme::TEXT),
                    );
                    ui.label(
                        RichText::new("Runs `p4 client -s -S <stream>`. Your pending changes may need to be shelved or reverted first.")
                            .size(10.5)
                            .color(theme::MUTED),
                    );
                    ui.add_space(6.0);
                    ui.checkbox(
                        &mut app.p4_queue_confirm_checked,
                        "I confirm switching this workspace stream",
                    );
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.button("Cancel").clicked() {
                            close = true;
                        }
                        if ui
                            .add_enabled(app.p4_queue_confirm_checked && app.p4_dev_mode, egui::Button::new("Confirm Switch Stream"))
                            .on_disabled_hover_text("Switch to Write mode and check the confirmation box.")
                            .clicked()
                        {
                            let s = stream.clone();
                            app.run_p4_write(format!("p4 client -s -S {s}"), move |cfg, dev| {
                                crate::vcs_p4::p4_switch_stream(&cfg, dev, &s)
                            });
                            app.refresh_p4();
                            close = true;
                        }
                    });
                }
                P4ConfirmAction::ReconcileApply { scope, preview_lines } => {
                    ui.label(
                        RichText::new(format!("p4 reconcile preview: {} file(s)", preview_lines.len()))
                            .strong()
                            .color(theme::ACCENT),
                    );
                    ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
                        for line in preview_lines.iter().take(200) {
                            ui.label(RichText::new(line).monospace().size(10.5));
                        }
                    });
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.button("Cancel").clicked() {
                            close = true;
                        }
                        if ui.button("Apply Reconcile").clicked() {
                            run_reconcile = Some(scope);
                            close = true;
                        }
                    });
                }
                P4ConfirmAction::LockedBinaryEdit { path, lockers } => {
                    theme::badge(ui, "BINARY LOCK WARNING", theme::ERROR, theme::ERROR_BG);
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(format!(
                            "{path} is currently opened/locked by: {}",
                            lockers.join(", ")
                        ))
                        .strong()
                        .color(theme::WARN),
                    );
                    ui.label(
                        RichText::new("UE5 binary assets (.uasset/.umap) cannot be merged. Force checkout only if coordinated with your teammate.")
                            .size(11.0)
                            .color(theme::MUTED),
                    );
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.button("Cancel").clicked() {
                            close = true;
                        }
                        if ui.button("Force Checkout Anyway").clicked() {
                            run_force_edit = Some(path);
                            close = true;
                        }
                    });
                }
                P4ConfirmAction::Unshelve => {
                    ui.label(RichText::new("Unshelve Changelist").strong().color(theme::ACCENT));
                    ui.add_sized(
                        Vec2::new(220.0, 24.0),
                        egui::TextEdit::singleline(&mut app.p4_unshelve_cl).hint_text("CL number..."),
                    );
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.button("Cancel").clicked() {
                            close = true;
                        }
                        if ui.button("Unshelve").clicked() {
                            run_unshelve = Some(app.p4_unshelve_cl.clone());
                            close = true;
                        }
                    });
                }
                P4ConfirmAction::NewChangelist => {
                    ui.label(RichText::new("Create New Pending Changelist").strong().color(theme::ACCENT));
                    ui.add_sized(
                        Vec2::new(450.0, 64.0),
                        egui::TextEdit::multiline(&mut app.p4_new_cl_desc)
                            .hint_text("Changelist description..."),
                    );
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.button("Cancel").clicked() {
                            close = true;
                        }
                        if ui.button("Create CL").clicked() {
                            run_new_cl = Some(app.p4_new_cl_desc.clone());
                            close = true;
                        }
                    });
                }
                P4ConfirmAction::ResolveConflicts { scope, lines } => {
                    ui.label(
                        RichText::new(format!("Conflicts detected: {} item(s)", lines.len()))
                            .strong()
                            .color(theme::WARN),
                    );
                    ScrollArea::vertical().max_height(180.0).show(ui, |ui| {
                        for l in &lines {
                            ui.label(RichText::new(l).monospace().size(10.5));
                        }
                    });
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.button("Cancel").clicked() {
                            close = true;
                        }
                        if ui.button("Auto-Merge (-am)").clicked() {
                            run_resolve = Some(("-am".into(), scope.clone()));
                            close = true;
                        }
                        if ui.button("Accept Theirs (-at)").clicked() {
                            run_resolve = Some(("-at".into(), scope.clone()));
                            close = true;
                        }
                        if ui.button("Accept Yours (-ay)").clicked() {
                            run_resolve = Some(("-ay".into(), scope));
                            close = true;
                        }
                    });
                }
                P4ConfirmAction::Submit => {}
            }
        });
    }
    if close {
        app.p4_confirm = None;
    }
    if let Some((path, unchanged_only)) = run_revert {
        let label = format!("p4 revert {}", if unchanged_only { "-a" } else { &path });
        app.run_p4_write(label, move |cfg, dev| {
            crate::vcs_p4::p4_revert(&cfg, dev, &path, unchanged_only)
        });
    }
    if let Some(scope) = run_sync {
        let force = app.p4_sync_force_flag;
        app.p4_sync_force_flag = false;
        let lbl = if force { "p4 sync -f" } else { "p4 sync" };
        app.run_p4_write(lbl.into(), move |cfg, dev| {
            crate::vcs_p4::p4_sync_force(&cfg, dev, &scope, force)
        });
    }
    if let Some(scope) = run_reconcile {
        app.run_p4_write("p4 reconcile".into(), move |cfg, dev| {
            crate::vcs_p4::p4_reconcile(&cfg, dev, &scope)
        });
    }
    if let Some(batches) = run_submit_batches {
        let desc = app.p4_submit_desc.clone();
        app.p4_submit_selected.clear();
        app.set_p4_select_all(false);
        app.p4_submit_allow_large = false;
        app.run_p4_batched_submit(desc, batches, 0);
    }
    if let Some(batches) = run_shelve_batches {
        let desc = app.p4_submit_desc.clone();
        app.run_p4_batched_shelve(desc, batches, 0, Vec::new());
    }
    if let Some(files) = run_shelve_files {
        let desc = app.p4_submit_desc.clone();
        app.run_p4_write("p4 shelve draft".into(), move |cfg, dev| {
            crate::vcs_p4::p4_shelve_files(&cfg, dev, &desc, &files)
        });
    }
    if let Some(files) = run_revert_blocked {
        app.run_p4_write("p4 revert blocked".into(), move |cfg, dev| {
            crate::vcs_p4::p4_revert_many(&cfg, dev, &files)
        });
    }
    if run_revert_unchanged {
        app.run_p4_write("p4 revert -a".into(), move |cfg, dev| {
            crate::vcs_p4::p4_revert(&cfg, dev, "", true)
        });
    }
    if let Some(p) = run_force_edit {
        app.run_p4_write(format!("p4 edit {p}"), move |cfg, dev| {
            crate::vcs_p4::p4_edit(&cfg, dev, &p)
        });
    }
    if let Some(cl) = run_unshelve {
        app.run_p4_write(format!("p4 unshelve -s {cl}"), move |cfg, dev| {
            crate::vcs_p4::p4_unshelve(&cfg, dev, &cl)
        });
    }
    if let Some(desc) = run_new_cl {
        app.run_p4_write("p4 change -i".into(), move |cfg, dev| {
            crate::vcs_p4::p4_new_changelist(&cfg, dev, &desc)
        });
    }
    if let Some((flag, scope)) = run_resolve {
        app.run_p4_write(format!("p4 resolve {flag}"), move |cfg, dev| {
            crate::vcs_p4::p4_resolve(&cfg, dev, &flag, &scope)
        });
    }
}
