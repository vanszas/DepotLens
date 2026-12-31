use super::*;

impl VersioningApp {
    fn drain_messages(&mut self) {
        let mut received_batch = false;
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                WorkerMsg::CompareBatch(job_id, batch) => {
                    if job_id == self.compare_job_id {
                        for entry in batch {
                            let is_mod = matches!(
                                entry.status,
                                CompareStatus::Modified | CompareStatus::BinaryDiff
                            );
                            let is_non_engine = !entry.rel_path.starts_with("Engine/")
                                && !entry.rel_path.starts_with("engine/");
                            if is_non_engine || is_mod {
                                if self.compare_entries.len() < 250_000 {
                                    self.compare_entries.push(entry);
                                    received_batch = true;
                                }
                            } else if self.compare_entries.len() < MAX_GUI_ENTRIES {
                                self.compare_entries.push(entry);
                                received_batch = true;
                            }
                        }
                    }
                }
                WorkerMsg::CompareDone(job_id, res) => {
                    if job_id != self.compare_job_id {
                        continue;
                    }
                    self.compare_busy = false;
                    self.compare_started = None;
                    match res {
                        Ok(stats) => {
                            let changed = stats.modified
                                + stats.only_left
                                + stats.only_right
                                + stats.binary_diff;
                            self.status_banner = if stats.cancelled {
                                format!(
                                    "Cancelled • {} scanned ({} changed) in {:.2}s",
                                    stats.total,
                                    changed,
                                    stats.elapsed_ms as f64 / 1000.0
                                )
                            } else {
                                format!(
                                    "Done: {} files in {:.2}s ({} changed)",
                                    stats.total,
                                    stats.elapsed_ms as f64 / 1000.0,
                                    changed
                                )
                            };
                            if !stats.cancelled {
                                if let Some(key) = self.last_cache_key.clone() {
                                    let entries_copy = self.compare_entries.clone();
                                    let stats_copy = stats.clone();
                                    thread::spawn(move || {
                                        save_scan_cache(&key, &CachedScan {
                                            stats: stats_copy,
                                            entries: entries_copy,
                                        });
                                    });
                                }
                            }
                            self.compare_stats = Some(stats);
                            self.compare_error = None;
                        }
                        Err(e) => {
                            self.compare_error = Some(e.clone());
                            self.status_banner = format!("Compare error: {e}");
                        }
                    }
                    self.tree_dirty = true;
                    self.last_tree_rebuild = Instant::now() - std::time::Duration::from_secs(1);
                }
                WorkerMsg::DiffDone(job_id, diff) => {
                    if job_id == self.diff_job_id {
                        self.diff_busy = false;
                        self.status_banner = format!("Diff loaded: {}", diff.rel_path);
                        self.selected_file_diff = Some(diff);
                    }
                }
                WorkerMsg::UpdateCheckDone(res) => {
                    self.update_check_busy = false;
                    self.update_check_result = Some(res);
                }
                WorkerMsg::P4Done(snap) => {
                    self.p4_busy = false;
                    self.status_banner = if snap.error.is_some() {
                        "Perforce error".into()
                    } else {
                        format!(
                            "Perforce: {} opened, {} CLs",
                            snap.opened.len(),
                            snap.changes.len()
                        )
                    };
                    if self.p4_depot_dir.trim().is_empty() {
                        if let Some(stream) = snap.info.get("Client stream") {
                            if !stream.trim().is_empty() {
                                self.p4_depot_dir = stream.trim().to_string();
                            }
                        }
                    }
                    self.p4_snapshot = Some(snap);
                    self.p4_cache_dirty = true;
                    if self.p4_storage_stats.is_empty() {
                        if let Some(st) = load_storage_cache(self.p4_config.workspace_dir.trim()) {
                            self.p4_storage_stats = st;
                        }
                    }
                }
                WorkerMsg::P4CacheLoaded(lines) => {
                    self.p4_cache_loading = false;
                    let count = lines.len();
                    self.p4_status_lines = lines;
                    self.p4_status_error = None;
                    self.p4_cache_dirty = true;
                    self.status_banner = format!("P4 cached • {count} changed (click Refresh to rescan)");
                }
                WorkerMsg::P4SubmitConflictDone(res) => {
                    self.p4_submit_conflict_busy = false;
                    self.p4_submit_conflicts = Some(res);
                }
                WorkerMsg::CompareStorageDone(dir_opt, stats) => {
                    if let Some(d) = dir_opt {
                        self.compare_folder_drill_busy = false;
                        self.compare_folder_drill_cache.insert(d, stats);
                    } else {
                        self.compare_storage_busy = false;
                        self.compare_storage_stats = stats;
                    }
                }
                WorkerMsg::P4HealthDone(ig, st) => {
                    self.p4_health_busy = false;
                    self.p4_ignore_status = ig;
                    save_storage_cache(self.p4_config.workspace_dir.trim(), &st);
                    self.p4_storage_stats = st;
                }
                WorkerMsg::P4FolderDrillDone(dir, stats) => {
                    self.p4_folder_drill_busy = false;
                    self.p4_folder_drill_cache.insert(dir, stats);
                }
                WorkerMsg::P4StatusLine(job_id, line) => {
                    if job_id == self.p4_status_job_id && self.p4_status_lines.len() < 250_000 {
                        self.p4_status_lines.push(line);
                        self.p4_cache_dirty = true;
                    }
                }
                WorkerMsg::P4StatusDone(job_id, res) => {
                    if job_id != self.p4_status_job_id {
                        continue;
                    }
                    self.p4_status_busy = false;
                    self.p4_status_started = None;
                    self.p4_cache_dirty = true;
                    match res {
                        Ok(count) => {
                            self.status_banner = format!("P4 scan done: {count} changed");
                            self.p4_status_error = None;
                            let ws = self.p4_config.workspace_dir.clone();
                            let client = self.p4_config.client.clone();
                            let lines_copy = self.p4_status_lines.clone();
                            let target_copy = self.p4_target;
                            let code_only_copy = self.p4_code_only;
                            thread::spawn(move || {
                                let key = p4_cache_key(&ws, &client, target_copy, code_only_copy);
                                save_p4_scan_cache(&key, &lines_copy);
                            });
                            if self.selected_p4_file.is_none() && !self.p4_status_lines.is_empty() {
                                let first = self.p4_status_lines[0].clone();
                                let raw = first
                                    .strip_prefix("M ")
                                    .or_else(|| first.strip_prefix("A "))
                                    .or_else(|| first.strip_prefix("D "))
                                    .unwrap_or(&first)
                                    .trim()
                                    .to_string();
                                if !raw.is_empty() {
                                    self.load_p4_diff(raw);
                                }
                            }
                        }
                        Err(e) => {
                            self.p4_status_error = Some(e);
                            self.status_banner = "P4 status failed".into();
                        }
                    }
                }
                WorkerMsg::P4DiffDone(label, res) => {
                    self.p4_diff_busy = false;
                    match res {
                        Ok(diff) => {
                            self.p4_file_diff = Some(diff);
                            self.p4_diff_error = None;
                            self.status_banner = format!("P4 diff loaded: {label}");
                        }
                        Err(e) => {
                            self.p4_diff_error = Some(e);
                            self.status_banner = format!("P4 diff error: {label}");
                        }
                    }
                }
                WorkerMsg::P4ClDone(_cl, detail, files) => {
                    self.p4_cl_detail = detail;
                    self.p4_cl_files = files;
                }
                WorkerMsg::P4LoginDone(res) => {
                    self.p4_busy = false;
                    match res {
                        Ok(msg) => {
                            self.p4_login_msg = Some((true, msg));
                            self.refresh_p4();
                        }
                        Err(err) => {
                            self.p4_login_msg = Some((false, err));
                            self.status_banner = "P4 login failed".into();
                        }
                    }
                }
                WorkerMsg::P4DefaultsDone(d) => {
                    let mut filled_any = false;
                    if self.p4_config.port.trim().is_empty() && !d.port.is_empty() {
                        self.p4_config.port = d.port;
                        filled_any = true;
                    }
                    if self.p4_config.user.trim().is_empty() && !d.user.is_empty() {
                        self.p4_config.user = d.user;
                        filled_any = true;
                    }
                    if self.p4_config.client.trim().is_empty() && !d.client.is_empty() {
                        self.p4_config.client = d.client;
                        filled_any = true;
                    }
                    if self.p4_config.workspace_dir.trim().is_empty()
                        && !self.left_path.trim().is_empty()
                    {
                        self.p4_config.workspace_dir = self.left_path.clone();
                    }
                    if let Some(ticket) = d.ticket_status {
                        self.p4_login_msg = Some((true, ticket));
                        self.refresh_p4();
                    } else if filled_any && !self.p4_config.port.is_empty() {
                        self.refresh_p4();
                    }
                }
                WorkerMsg::P4DepotDone(_prefix, res) => {
                    self.p4_depot_busy = false;
                    match res {
                        Ok(entries) => {
                            self.p4_depot_entries = entries;
                            self.p4_depot_error = None;
                        }
                        Err(e) => {
                            self.p4_depot_error = Some(e);
                        }
                    }
                }
                WorkerMsg::P4DepotTreeNodeDone(path, res) => {
                    self.p4_depot_loading_nodes.remove(&path);
                    match res {
                        Ok(list) => {
                            self.p4_depot_tree_cache.insert(path, list);
                            self.p4_depot_error = None;
                        }
                        Err(e) => {
                            self.p4_depot_error = Some(e);
                        }
                    }
                }
                WorkerMsg::ActivityLogsDone(rows, days) => {
                    self.local_logs_busy = false;
                    self.local_logs = rows;
                    self.local_log_days = days;
                }
                WorkerMsg::ActivityDiffDone(rel, maybe_diff) => {
                    self.p4_diff_busy = false;
                    if let Some(unified) = maybe_diff {
                        self.p4_file_diff = Some(crate::activity_db::unified_to_diff_result(rel, unified));
                        self.p4_diff_error = None;
                        self.p4_right_tab = P4RightTab::Diff;
                    } else {
                        self.p4_diff_error = Some("No stored diff snapshot for this entry.".into());
                    }
                }
                WorkerMsg::P4DepotActivityDone(act) => {
                    self.p4_depot_activity_busy = false;
                    self.p4_depot_activity = Some(act);
                }
                WorkerMsg::P4FileMetaDone(_dp, meta, history) => {
                    self.p4_file_meta = meta;
                    self.p4_file_history = history;
                }
                WorkerMsg::P4AnnotateDone(_dp, res) => {
                    self.p4_annotate_busy = false;
                    match res {
                        Ok(lines) => self.p4_file_annotate = lines,
                        Err(e) => self.status_banner = format!("Blame error: {e}"),
                    }
                }
                WorkerMsg::P4TeamDone(opened, clients, err) => {
                    self.p4_team_busy = false;
                    self.p4_team_opened = opened;
                    self.p4_team_clients = clients;
                    self.p4_team_error = err;
                }
                WorkerMsg::P4PreviewDone(kind, scope, res) => {
                    self.p4_write_busy = false;
                    match res {
                        Ok(lines) => {
                            if lines.is_empty() {
                                self.status_banner = if kind == "resolve" {
                                    "p4 resolve: no conflicts".into()
                                } else {
                                    format!("p4 {kind}: already up to date")
                                };
                            } else if kind == "sync" {
                                self.p4_queue_confirm_checked = false;
                                self.p4_sync_force_flag = false;
                                self.p4_confirm = Some(P4ConfirmAction::SyncApply {
                                    scope,
                                    preview_lines: lines,
                                });
                            } else if kind == "resolve" {
                                self.p4_confirm = Some(P4ConfirmAction::ResolveConflicts {
                                    scope,
                                    lines,
                                });
                            } else {
                                self.p4_confirm = Some(P4ConfirmAction::ReconcileApply {
                                    scope,
                                    preview_lines: lines,
                                });
                            }
                        }
                        Err(e) => {
                            self.status_banner = format!("p4 {kind} -n error: {e}");
                        }
                    }
                }
                WorkerMsg::ConsoleLine(entry) => {
                    self.push_console_log(entry.level, entry.text);
                }
                WorkerMsg::BatchProgress {
                    batch_done,
                    total_batches,
                    files_done,
                    total_files,
                    bytes_done,
                    total_bytes,
                } => {
                    self.p4_batch_progress = Some((
                        batch_done,
                        total_batches,
                        files_done,
                        total_files,
                        bytes_done,
                        total_bytes,
                    ));
                    if bytes_done >= 5 * 1024 * 1024 {
                        if let Some(started) = self.p4_batch_started_at {
                            let elapsed = started.elapsed().as_secs_f64();
                            if elapsed >= 2.0 {
                                let real_mb_s = ((bytes_done as f64 / (1024.0 * 1024.0)) / elapsed).clamp(0.2, 200.0);
                                let server = self.p4_config.port.trim().to_string();
                                self.p4_benchmark = Some(Ok(vcs_p4::NetworkBenchmarkResult {
                                    server: if server.is_empty() { "active".into() } else { server },
                                    ping_ms: self.p4_benchmark.as_ref().and_then(|r| r.as_ref().ok()).map(|b| b.ping_ms).unwrap_or(0.0),
                                    single_mb_s: real_mb_s,
                                    parallel_mb_s: real_mb_s,
                                    note: "Live measured during active upload".to_string(),
                                }));
                            }
                        }
                    }
                }
                WorkerMsg::P4PreviewLoaded(source, items) => {
                    if source == self.p4_preview_source {
                        self.p4_preview_loading = false;
                        self.p4_preview_items = items;
                        self.p4_submit_selected.clear();
                        for g in &self.p4_preview_items {
                            if g.level != vcs_p4::UploadGuardLevel::HardBlock {
                                self.p4_submit_selected.insert(g.depot_path.clone());
                            }
                        }
                        self.p4_preview_rev = self.p4_preview_rev.wrapping_add(1);
                    }
                }
                WorkerMsg::P4BenchmarkDone(res) => {
                    self.p4_benchmark_busy = false;
                    self.p4_benchmark_last = Some(Instant::now());
                    if let Ok(ref b) = res {
                        self.p4_ping_history.push(b.ping_ms);
                        if self.p4_ping_history.len() > 16 {
                            let excess = self.p4_ping_history.len() - 16;
                            self.p4_ping_history.drain(0..excess);
                        }
                    }
                    self.p4_benchmark = Some(res);
                }
                WorkerMsg::P4LockCheckDone(locks) => {
                    self.p4_lock_check_busy = false;
                    self.p4_lock_conflicts = locks;
                }
                WorkerMsg::P4ShelveBatchProgress {
                    batch_done,
                    total_batches,
                    files_done,
                    total_files,
                    bytes_done,
                    total_bytes,
                    cl_num,
                } => {
                    self.p4_batch_progress = Some((
                        batch_done,
                        total_batches,
                        files_done,
                        total_files,
                        bytes_done,
                        total_bytes,
                    ));
                    if let Some(ref mut q) = self.p4_saved_queue {
                        q.next_phase_idx = batch_done;
                        if let Some(cl) = cl_num {
                            if !q.shelved_cls.contains(&cl) {
                                q.shelved_cls.push(cl);
                            }
                        }
                        save_upload_queue(q);
                    }
                }
                WorkerMsg::P4ShelveDone(all_cls) => {
                    self.p4_write_busy = false;
                    self.p4_batch_progress = None;
                    self.p4_batch_started_at = None;
                    if let Some(ref mut q) = self.p4_saved_queue {
                        q.next_phase_idx = q.batches.len();
                        q.shelved_cls = all_cls.clone();
                        save_upload_queue(q);
                    }
                    let msg = format!(
                        "Draft shelve complete: {} CL(s) ready to publish ({})",
                        all_cls.len(),
                        all_cls.join(", ")
                    );
                    self.push_console_log(ConsoleLogLevel::Ok, msg.clone());
                    self.status_banner = msg;
                    notify_desktop_beep();
                }
                WorkerMsg::P4BatchFailed {
                    desc,
                    batches,
                    failed_idx,
                    error,
                } => {
                    self.p4_write_busy = false;
                    self.p4_batch_started_at = None;
                    let total = batches.len();
                    self.push_console_log(
                        ConsoleLogLevel::Err,
                        format!("Upload paused at Phase {}/{total}: {error}", failed_idx + 1),
                    );
                    self.status_banner = format!("Upload failed at Phase {}/{total}: {error}", failed_idx + 1);
                    let q_save = SavedUploadQueue {
                        is_shelve: false,
                        description: desc.clone(),
                        use_parallel: self.p4_use_parallel,
                        batches: batches.clone(),
                        next_phase_idx: failed_idx,
                        shelved_cls: Vec::new(),
                    };
                    save_upload_queue(&q_save);
                    self.p4_saved_queue = Some(q_save);
                    self.p4_failed_batches = Some((desc, batches, failed_idx));
                }
                WorkerMsg::P4WriteDone(label, res) => {
                    self.p4_write_busy = false;
                    self.p4_batch_progress = None;
                    self.p4_batch_started_at = None;
                    match res {
                        Ok(out) => {
                            let summary = out.lines().next().unwrap_or("OK").to_string();
                            self.p4_action_log.insert(0, format!("[OK] {label}: {summary}"));
                            self.push_console_log(ConsoleLogLevel::Ok, format!("{label}: {summary}"));
                            self.status_banner = format!("{label}: {summary}");
                            self.refresh_p4();
                        }
                        Err(e) => {
                            self.p4_action_log.insert(0, format!("[ERR] {label}: {e}"));
                            self.push_console_log(ConsoleLogLevel::Err, format!("{label}: {e}"));
                            self.status_banner = format!("{label} failed: {e}");
                        }
                    }
                    if self.p4_action_log.len() > 100 {
                        self.p4_action_log.truncate(100);
                    }
                }
                WorkerMsg::CompareSilentDone(key, entries, stats, scoped_project) => {
                    self.compare_silent_busy = false;
                    self.compare_started = None;
                    self.last_compare_sync = Instant::now();
                    let old_sel_sig = self.selected_compare_file.as_deref().and_then(|sel| {
                        self.compare_entries
                            .iter()
                            .find(|e| e.rel_path == sel)
                            .map(|e| (e.status, e.left_size, e.right_size))
                    });
                    let elapsed_ms = stats.elapsed_ms;
                    if scoped_project && !self.detected_game_dirs.is_empty() {
                        let game_dirs = &self.detected_game_dirs;
                        let mut merged: Vec<CompareEntry> = self
                            .compare_entries
                            .iter()
                            .filter(|e| {
                                let top = e.rel_path.split_once('/').map(|(t, _)| t).unwrap_or("");
                                !game_dirs.iter().any(|g| g.eq_ignore_ascii_case(top))
                            })
                            .cloned()
                            .collect();
                        merged.extend(entries);
                        let mut s = stats;
                        s.modified = 0;
                        s.only_left = 0;
                        s.only_right = 0;
                        s.binary_diff = 0;
                        s.identical = 0;
                        for e in &merged {
                            match e.status {
                                CompareStatus::Modified => s.modified += 1,
                                CompareStatus::OnlyLeft => s.only_left += 1,
                                CompareStatus::OnlyRight => s.only_right += 1,
                                CompareStatus::BinaryDiff => s.binary_diff += 1,
                                CompareStatus::Identical => s.identical += 1,
                            }
                        }
                        self.compare_entries = merged;
                        self.compare_stats = Some(s);
                    } else {
                        self.compare_entries = entries;
                        self.compare_stats = Some(stats);
                    }
                    let changed_cnt = self
                        .compare_stats
                        .as_ref()
                        .map(|s| s.modified + s.only_left + s.only_right + s.binary_diff)
                        .unwrap_or(0);
                    let secs = elapsed_ms as f64 / 1000.0;
                    self.tree_dirty = true;
                    self.last_tree_rebuild = Instant::now() - std::time::Duration::from_secs(1);
                    self.status_banner = format!(
                        "Synced ({secs:.1}s) • {changed_cnt} changed{}",
                        if scoped_project { " [Project fast]" } else { "" }
                    );
                    let entries_copy = self.compare_entries.clone();
                    if let Some(stats_copy) = self.compare_stats.clone() {
                        thread::spawn(move || {
                            save_scan_cache(
                                &key,
                                &CachedScan {
                                    stats: stats_copy,
                                    entries: entries_copy,
                                },
                            );
                        });
                    }
                    let new_sel_sig = self.selected_compare_file.as_deref().and_then(|sel| {
                        self.compare_entries
                            .iter()
                            .find(|e| e.rel_path == sel)
                            .map(|e| (e.status, e.left_size, e.right_size))
                    });
                    if !self.compare_edit_mode && old_sel_sig != new_sel_sig {
                        if let Some(f) = self.selected_compare_file.clone() {
                            if new_sel_sig.is_some() {
                                self.load_compare_diff(f);
                            }
                        }
                    }
                }
                WorkerMsg::P4SilentDone(key, lines) => {
                    self.p4_silent_busy = false;
                    self.p4_status_started = None;
                    self.last_p4_sync = Instant::now();
                    if !lines.is_empty() && self.p4_status_lines != lines {
                        self.p4_status_lines = lines;
                        self.p4_cache_dirty = true;
                        let lc = self.p4_status_lines.clone();
                        thread::spawn(move || save_p4_scan_cache(&key, &lc));
                    }
                    self.status_banner = format!("P4 synced • {} changed", self.p4_status_lines.len());
                }
            }
        }
        if received_batch {
            self.tree_dirty = true;
        }
    }
}

impl eframe::App for VersioningApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_ai_submit_request();
        let mut zoom_changed = false;
        if ctx.input(|i| i.modifiers.ctrl) {
            if ctx.input(|i| i.raw_scroll_delta.y > 0.0) {
                self.ui_zoom += 0.05;
                zoom_changed = true;
            } else if ctx.input(|i| i.raw_scroll_delta.y < 0.0) {
                self.ui_zoom -= 0.05;
                zoom_changed = true;
            }
        }
        if shortcut_pressed(ctx, &self.keybindings.zoom_in) {
            self.ui_zoom += 0.08;
            zoom_changed = true;
        } else if shortcut_pressed(ctx, &self.keybindings.zoom_out) {
            self.ui_zoom -= 0.08;
            zoom_changed = true;
        } else if shortcut_pressed(ctx, &self.keybindings.zoom_reset) {
            self.ui_zoom = 1.0;
            zoom_changed = true;
        }
        if zoom_changed {
            self.ui_zoom = self.ui_zoom.clamp(0.70, 1.60);
            self.save_config();
        }
        ctx.set_zoom_factor(self.ui_zoom);

        if shortcut_pressed(ctx, &self.keybindings.quick_find) {
            self.quick_find_open = true;
            self.quick_find_idx = 0;
        }
        if self.quick_find_open && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.quick_find_open = false;
        }

        self.drain_messages();
        if self.page == Page::Compare {
            self.rebuild_flat_tree_if_needed();
        } else if self.page == Page::Perforce
            && !self.p4_initial_synced
            && !self.p4_status_lines.is_empty()
        {
            self.scan_p4_silent();
        }
        let focused = ctx.input(|i| i.focused);
        if focused && !self.window_was_focused {
            if self.page == Page::Compare && self.last_compare_sync.elapsed().as_secs() >= 2 {
                self.start_compare_silent();
            } else if self.page == Page::Perforce && self.last_p4_sync.elapsed().as_secs() >= 60 {
                self.refresh_p4();
            }
        }
        self.window_was_focused = focused;

        if self.compare_busy
            || self.compare_silent_busy
            || self.diff_busy
            || self.p4_busy
            || self.p4_diff_busy
            || self.p4_status_busy
            || self.p4_silent_busy
            || self.p4_depot_busy
            || !self.p4_depot_loading_nodes.is_empty()
            || self.p4_depot_activity_busy
            || self.local_logs_busy
            || self.p4_team_busy
            || self.p4_annotate_busy
            || self.p4_write_busy
        {
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
        }

        // Frameless edge-to-edge top titlebar (42px, Obsidian Monochrome)
        egui::TopBottomPanel::top("header")
            .exact_height(42.0)
            .frame(
                egui::Frame::new()
                    .fill(theme::SIDEBAR)
                    .stroke(Stroke::new(1.0_f32, theme::BORDER))
                    .inner_margin(Margin::symmetric(12, 6)),
            )
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    let (mark, _) = ui.allocate_exact_size(Vec2::splat(22.0), egui::Sense::hover());
                    ui.painter().rect_filled(mark, egui::CornerRadius::same(5), theme::ACCENT);
                    ui.painter().text(
                        mark.center(),
                        egui::Align2::CENTER_CENTER,
                        "DL",
                        egui::FontId::monospace(10.0),
                        theme::ACCENT_TEXT,
                    );
                    ui.label(RichText::new("DepotLens").size(13.0).strong().color(theme::TEXT));
                    ui.label(RichText::new("/").size(12.0).color(theme::MUTED));
                    let title = match self.page {
                        Page::Overview => "Overview",
                        Page::Perforce => "P4",
                        Page::Compare => "Compare",
                        Page::Activity => "Dev Log",
                        Page::Mcp => "MCP",
                        Page::Settings => "Settings",
                    };
                    ui.label(RichText::new(title).size(12.5).color(theme::MUTED));

                    ui.add_space(10.0);
                    let prof_lbl = if self.active_profile_name.is_empty() {
                        "Profiles".to_string()
                    } else {
                        self.active_profile_name.clone()
                    };
                    let mut apply_prof: Option<String> = None;
                    let mut del_prof: Option<String> = None;
                    let mut save_prof = false;
                    ui.menu_button(
                        RichText::new(format!("{prof_lbl} v")).size(10.5).color(theme::TEXT),
                        |ui| {
                            if self.workspace_profiles.is_empty() {
                                ui.label(RichText::new("No saved profiles").size(10.5).color(theme::MUTED));
                            } else {
                                for p in &self.workspace_profiles {
                                    ui.horizontal(|ui| {
                                        let is_act = p.name == self.active_profile_name;
                                        if ui.selectable_label(is_act, &p.name).clicked() {
                                            apply_prof = Some(p.name.clone());
                                            ui.close_menu();
                                        }
                                        if ui.small_button("×").on_hover_text("Delete profile").clicked() {
                                            del_prof = Some(p.name.clone());
                                        }
                                    });
                                }
                            }
                            ui.separator();
                            ui.horizontal(|ui| {
                                ui.add_sized(
                                    Vec2::new(120.0, 20.0),
                                    egui::TextEdit::singleline(&mut self.new_profile_name)
                                        .hint_text("Profile name..."),
                                );
                                if ui.small_button("Save Current").clicked() {
                                    save_prof = true;
                                    ui.close_menu();
                                }
                            });
                            ui.separator();
                            if ui.button("+ Add User / Setup...").clicked() {
                                self.page = Page::Settings;
                                self.settings_tab = SettingsTab::Setup;
                                ui.close_menu();
                            }
                        },
                    );
                    if let Some(n) = apply_prof {
                        self.apply_workspace_profile(&n);
                    }
                    if let Some(n) = del_prof {
                        self.delete_workspace_profile(&n);
                    }
                    if save_prof {
                        let name = std::mem::take(&mut self.new_profile_name);
                        self.save_current_as_profile(name);
                    }

                    ui.add_space(10.0);
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new("Search... (Ctrl+F)")
                                    .size(11.0)
                                    .color(theme::MUTED),
                            )
                            .fill(theme::INPUT_BG)
                            .stroke(Stroke::new(1.0_f32, theme::BORDER))
                            .corner_radius(egui::CornerRadius::same(5))
                            .min_size(Vec2::new(150.0, 24.0)),
                        )
                        .on_hover_text("Open quick search (Ctrl+F)")
                        .clicked()
                    {
                        self.quick_find_open = true;
                        self.quick_find_idx = 0;
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        if ui
                            .add(
                                egui::Button::new(RichText::new("×").size(14.0).color(theme::MUTED))
                                    .fill(Color32::TRANSPARENT)
                                    .stroke(Stroke::NONE)
                                    .corner_radius(egui::CornerRadius::same(4))
                                    .min_size(Vec2::new(28.0, 24.0)),
                            )
                            .on_hover_text("Close")
                            .clicked()
                        {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                        let is_max = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
                        if ui
                            .add(
                                egui::Button::new(RichText::new(if is_max { "❐" } else { "□" }).size(11.5).color(theme::MUTED))
                                    .fill(Color32::TRANSPARENT)
                                    .stroke(Stroke::NONE)
                                    .corner_radius(egui::CornerRadius::same(4))
                                    .min_size(Vec2::new(28.0, 24.0)),
                            )
                            .on_hover_text(if is_max { "Restore" } else { "Maximize" })
                            .clicked()
                        {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!is_max));
                        }
                        if ui
                            .add(
                                egui::Button::new(RichText::new("—").size(11.5).color(theme::MUTED))
                                    .fill(Color32::TRANSPARENT)
                                    .stroke(Stroke::NONE)
                                    .corner_radius(egui::CornerRadius::same(4))
                                    .min_size(Vec2::new(28.0, 24.0)),
                            )
                            .on_hover_text("Minimize")
                            .clicked()
                        {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                        }

                        ui.separator();
                        let mut z_chg = false;
                        if ui::icons::button(ui, ui::icons::Icon::ZoomIn, Vec2::splat(22.0), false, false, "Zoom in (Ctrl + / Ctrl+Scroll)").clicked() {
                            self.ui_zoom = (self.ui_zoom + 0.08).clamp(0.70, 1.60);
                            z_chg = true;
                        }
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new(format!("{}%", (self.ui_zoom * 100.0).round() as i32))
                                        .monospace()
                                        .size(10.5)
                                        .color(theme::TEXT),
                                )
                                .fill(theme::PANEL)
                                .stroke(Stroke::new(1.0_f32, theme::BORDER))
                                .corner_radius(egui::CornerRadius::same(4))
                                .min_size(Vec2::new(40.0, 22.0)),
                            )
                            .on_hover_text("Reset zoom (Ctrl+0)")
                            .clicked()
                        {
                            self.ui_zoom = 1.0;
                            z_chg = true;
                        }
                        if ui::icons::button(ui, ui::icons::Icon::ZoomOut, Vec2::splat(22.0), false, false, "Zoom out (Ctrl - / Ctrl+Scroll)").clicked() {
                            self.ui_zoom = (self.ui_zoom - 0.08).clamp(0.70, 1.60);
                            z_chg = true;
                        }
                        if z_chg {
                            self.save_config();
                            ctx.set_zoom_factor(self.ui_zoom);
                        }
                        ui.separator();
                        ui.add(
                            egui::Label::new(
                                RichText::new(&self.status_banner)
                                    .size(11.0)
                                    .color(theme::MUTED),
                            )
                            .truncate(),
                        );
                        if self.compare_silent_busy || self.p4_silent_busy {
                            ui.add(egui::Spinner::new().size(13.0).color(theme::ACCENT));
                        }
                        // Drag / double-click maximize ONLY on the remaining empty middle space
                        let drag_w = ui.available_width().max(24.0);
                        let drag_resp = ui.allocate_response(Vec2::new(drag_w, 28.0), egui::Sense::click_and_drag());
                        if drag_resp.drag_started_by(egui::PointerButton::Primary) {
                            ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                        }
                        if drag_resp.double_clicked() {
                            let is_max = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
                            ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!is_max));
                        }
                    });
                });
            });

        // Slim 46px obsidian icon-rail sidebar (all pages preserved)
        egui::SidePanel::left("sidebar")
            .exact_width(46.0)
            .resizable(false)
            .frame(
                egui::Frame::new()
                    .fill(theme::SIDEBAR)
                    .stroke(Stroke::new(1.0_f32, theme::BORDER))
                    .inner_margin(Margin::symmetric(6, 10)),
            )
            .show(ctx, |ui| {
                ui.vertical_centered(|ui| {
                    if ui::icons::nav_button(
                        ui,
                        ui::icons::Icon::Perforce,
                        self.page == Page::Perforce,
                        "Perforce (P4)",
                    )
                    .clicked()
                    {
                        self.page = Page::Perforce;
                    }
                    ui.add_space(6.0);
                    if ui::icons::nav_button(
                        ui,
                        ui::icons::Icon::Compare,
                        self.page == Page::Compare,
                        "Compare",
                    )
                    .clicked()
                    {
                        self.page = Page::Compare;
                    }
                    ui.add_space(6.0);
                    if ui::icons::nav_button(
                        ui,
                        ui::icons::Icon::History,
                        self.page == Page::Activity,
                        "Local Dev Log (SQLite)",
                    )
                    .clicked()
                    {
                        self.page = Page::Activity;
                        self.refresh_local_logs();
                    }
                    ui.add_space(6.0);
                    if ui::icons::nav_button(
                        ui,
                        ui::icons::Icon::Mcp,
                        self.page == Page::Mcp,
                        "MCP Server",
                    )
                    .clicked()
                    {
                        self.page = Page::Mcp;
                    }
                    ui.with_layout(egui::Layout::bottom_up(egui::Align::Center), |ui| {
                        ui.add_space(6.0);
                        if ui::icons::nav_button(
                            ui,
                            ui::icons::Icon::Settings,
                            self.page == Page::Settings,
                            "Settings (Updates, Shortcuts, Changelog)",
                        )
                        .clicked()
                        {
                            self.page = Page::Settings;
                        }
                    });
                });
            });

        // Main workspace: edge-to-edge for Compare, Perforce & Dev Log
        let pad = match self.page {
            Page::Compare | Page::Perforce | Page::Activity => Margin::ZERO,
            _ => Margin::symmetric(12, 10),
        };
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(theme::BG).inner_margin(pad))
            .show(ctx, |ui| match self.page {
                Page::Overview => ui::overview_view::show(self, ui),
                Page::Perforce => ui::p4_view::show(self, ui),
                Page::Compare => ui::compare_view::show(self, ui),
                Page::Activity => ui::p4_view::show_local_activity_page(self, ui),
                Page::Mcp => ui::mcp_view::show(self, ui),
                Page::Settings => ui::settings_view::show(self, ui),
            });

        self.render_frameless_edge_resize(ctx);
        self.render_quick_find_palette(ctx);

        if self.diff_mode == DiffMode::Unified {
            // A -> B source bar above unified diff
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.save_config();
    }
}

fn notify_desktop_beep() {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = std::process::Command::new("rundll32.exe")
            .args(["user32.dll,MessageBeep", "0"])
            .creation_flags(0x08000000)
            .spawn();
    }
}

