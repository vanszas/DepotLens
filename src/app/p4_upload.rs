use super::*;

impl VersioningApp {
    pub fn run_p4_network_benchmark(&mut self) {
        if self.p4_benchmark_busy {
            return;
        }
        self.p4_benchmark_busy = true;
        self.p4_benchmark_last = Some(Instant::now());
        let cfg = self.p4_config.clone();
        let tx = self.tx.clone();
        thread::spawn(move || {
            let res = vcs_p4::benchmark_p4_network(&cfg);
            let _ = tx.send(WorkerMsg::P4BenchmarkDone(res));
        });
    }

    pub fn is_p4_file_checked(&self, path: &str) -> bool {
        if self.p4_select_all_mode {
            !self.p4_unchecked_files.contains(path)
        } else {
            self.p4_checked_files.contains(path)
        }
    }

    pub fn toggle_p4_file_checked(&mut self, path: String) {
        if self.p4_select_all_mode {
            if !self.p4_unchecked_files.remove(&path) {
                self.p4_unchecked_files.insert(path);
            }
        } else if !self.p4_checked_files.remove(&path) {
            self.p4_checked_files.insert(path);
        }
    }

    pub fn set_p4_select_all(&mut self, on: bool) {
        self.p4_select_all_mode = on;
        self.p4_checked_files.clear();
        self.p4_unchecked_files.clear();
    }

    pub fn p4_checked_count(&self, visible_len: usize) -> usize {
        if self.p4_select_all_mode {
            visible_len.saturating_sub(self.p4_unchecked_files.len())
        } else {
            self.p4_checked_files.len().min(visible_len)
        }
    }

    pub fn has_any_p4_checked(&self) -> bool {
        self.p4_select_all_mode || !self.p4_checked_files.is_empty()
    }

    pub fn ensure_p4_preview_filtered_indices(&mut self) {
        let sig = (
            self.p4_preview_rev,
            self.p4_submit_filter.clone(),
            self.p4_submit_filter_mode,
            self.p4_selected_phase_filter,
            self.p4_review_scope.clone(),
            self.p4_review_status_filter,
            self.p4_review_code_only,
        );
        if self.p4_preview_filter_sig == sig {
            return;
        }
        let q = self.p4_submit_filter.trim().to_ascii_lowercase();
        let mode = self.p4_submit_filter_mode;
        let pf = self.p4_selected_phase_filter;
        let scope = self.p4_review_scope.trim().to_ascii_lowercase();
        let status_f = self.p4_review_status_filter;
        let code_only = self.p4_review_code_only;
        let ws_prefix = self
            .p4_config
            .workspace_dir
            .trim()
            .replace('\\', "/")
            .to_ascii_lowercase();
        let mut out = Vec::new();
        for (i, g) in self.p4_preview_items.iter().enumerate() {
            if let Some(target_p) = pf {
                if self.p4_cached_batch_of_file.get(&g.depot_path).copied() != Some(target_p) {
                    continue;
                }
            }
            if !scope.is_empty() {
                let norm = g.depot_path.replace('\\', "/");
                let rel = if !ws_prefix.is_empty() && norm.to_ascii_lowercase().starts_with(&ws_prefix) {
                    norm[ws_prefix.len()..].trim_start_matches('/')
                } else if let Some(after) = norm.strip_prefix("//") {
                    after.splitn(3, '/').nth(2).unwrap_or("")
                } else {
                    norm.trim_start_matches('/')
                };
                let first = rel.split('/').next().unwrap_or("(root)");
                let seg = if rel.contains('/') { first } else { "(root)" };
                if !seg.eq_ignore_ascii_case(&scope) {
                    continue;
                }
            }
            let al = g.action.to_ascii_lowercase();
            let status_ok = match status_f {
                CompareFilter::Modified => !al.contains("add") && !al.contains("delete"),
                CompareFilter::OnlyRight => al.contains("add"),
                CompareFilter::OnlyLeft => al.contains("delete"),
                _ => true,
            };
            if !status_ok {
                continue;
            }
            if mode == 1 && g.level == vcs_p4::UploadGuardLevel::Safe {
                continue;
            }
            if code_only && !compare::is_code_ext(&g.depot_path) {
                continue;
            }
            if !q.is_empty() && !g.depot_path.to_ascii_lowercase().contains(&q) {
                continue;
            }
            out.push(i);
        }
        self.p4_preview_filtered_indices = out;
        self.p4_preview_filter_sig = sig;
    }

    pub fn open_p4_external_diff(&mut self, path: String, editor: crate::editors::DetectedEditor) {
        let ws_root = PathBuf::from(self.p4_config.workspace_dir.trim());
        let cfg = self.p4_config.clone();
        let fname = path
            .split('#')
            .next()
            .unwrap_or(&path)
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or("file")
            .to_string();
        self.push_console_log(
            ConsoleLogLevel::Info,
            format!("Opening external diff in {}: {fname}", editor.name),
        );
        thread::spawn(move || {
            let local_opt = vcs_p4::resolve_local_path_for_depot(&ws_root, &path);
            let local_exists = local_opt.as_ref().map(|p| p.is_file()).unwrap_or(false);
            if let Ok(depot_text) = vcs_p4::p4_print_file(&cfg, &path) {
                if let Some(local_path) = local_opt.as_ref().filter(|p| p.is_file()) {
                    let dir = std::env::temp_dir().join("versioning_ext_diff");
                    let _ = std::fs::create_dir_all(&dir);
                    let temp = dir.join(format!("DEPOT_{fname}"));
                    if std::fs::write(&temp, depot_text.as_bytes()).is_ok() {
                        crate::editors::open_diff(&editor, &temp, local_path);
                        return;
                    }
                }
            }
            if local_exists {
                if let Some(lp) = local_opt {
                    crate::editors::open_file(&editor, &lp, None);
                }
            }
        });
    }

    pub fn ensure_p4_preview_cache(&mut self) {
        if self.p4_preview_cache_rev == self.p4_preview_rev {
            return;
        }
        let mut blocked = Vec::new();
        let mut selected: Vec<&vcs_p4::UploadGuardItem> = Vec::new();
        let mut scope_counts: HashMap<String, usize> = HashMap::new();
        let ws_prefix = self
            .p4_config
            .workspace_dir
            .trim()
            .replace('\\', "/")
            .to_ascii_lowercase();
        let mut total_bytes = 0u64;
        let mut add_cnt = 0usize;
        let mut edit_cnt = 0usize;
        let mut del_cnt = 0usize;
        let mut has_sel_blocked = false;
        let mut has_sel_large = false;
        for g in &self.p4_preview_items {
            let norm = g.depot_path.replace('\\', "/");
            let rel = if !ws_prefix.is_empty() && norm.to_ascii_lowercase().starts_with(&ws_prefix) {
                norm[ws_prefix.len()..].trim_start_matches('/')
            } else if let Some(after) = norm.strip_prefix("//") {
                after.splitn(3, '/').nth(2).unwrap_or("")
            } else {
                norm.trim_start_matches('/')
            };
            let scope_key = if rel.contains('/') {
                rel.split('/').next().unwrap_or("(root)")
            } else {
                "(root)"
            };
            *scope_counts.entry(scope_key.to_string()).or_insert(0) += 1;
            if g.level == vcs_p4::UploadGuardLevel::HardBlock {
                blocked.push(g.depot_path.clone());
            }
            if self.p4_submit_selected.contains(&g.depot_path) {
                selected.push(g);
                total_bytes = total_bytes.saturating_add(g.size_bytes);
                let al = g.action.to_ascii_lowercase();
                if al.contains("add") {
                    add_cnt += 1;
                } else if al.contains("delete") {
                    del_cnt += 1;
                } else {
                    edit_cnt += 1;
                }
                if g.level == vcs_p4::UploadGuardLevel::HardBlock {
                    has_sel_blocked = true;
                } else if g.level == vcs_p4::UploadGuardLevel::WarnLarge {
                    has_sel_large = true;
                }
            }
        }
        let (auto_files, auto_mb) = if selected.len() >= 10_000 {
            (2500usize, 2048u64)
        } else if selected.len() >= 1_000 {
            (1000usize, 1024u64)
        } else {
            (500usize, 250u64)
        };
        let phases = if self.p4_auto_batch {
            vcs_p4::plan_upload_phases(&selected, auto_files, auto_mb * 1024 * 1024)
        } else if selected.is_empty() {
            Vec::new()
        } else {
            vec![vcs_p4::UploadBatch {
                index: 1,
                total: 1,
                label: "All Selected".to_string(),
                files: selected.iter().map(|g| g.depot_path.clone()).collect(),
                total_bytes,
                add_count: add_cnt,
                edit_count: edit_cnt,
                delete_count: del_cnt,
                warn_count: selected
                    .iter()
                    .filter(|g| g.level == vcs_p4::UploadGuardLevel::WarnLarge)
                    .count(),
            }]
        };
        let mut batch_of_file = HashMap::with_capacity(selected.len());
        for b in &phases {
            for f in &b.files {
                batch_of_file.insert(f.clone(), b.index);
            }
        }
        let blocked_cnt = blocked.len();
        self.p4_cached_stats = (
            selected.len(),
            total_bytes,
            add_cnt,
            edit_cnt,
            del_cnt,
            blocked_cnt,
            has_sel_blocked,
            has_sel_large,
        );
        let mut scope_pills: Vec<(String, usize)> = scope_counts.into_iter().collect();
        scope_pills.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        self.p4_review_scope_pills = scope_pills;
        self.p4_cached_blocked = blocked;
        self.p4_cached_phases = phases;
        self.p4_cached_batch_of_file = batch_of_file;
        self.p4_preview_cache_rev = self.p4_preview_rev;
    }

    pub fn reload_p4_preview_source(&mut self, source: u8) {
        self.p4_preview_source = source;
        self.p4_dry_run_lines.clear();
        self.p4_selected_phase_filter = None;
        self.p4_review_scope.clear();
        self.p4_review_status_filter = CompareFilter::Changed;
        self.p4_review_code_only = false;
        let ws_root = PathBuf::from(self.p4_config.workspace_dir.trim());
        let pairs: Vec<(String, String)> = match source {
            1 => {
                let mut out = Vec::new();
                for it in self.p4_visible_items.iter() {
                    if self.is_p4_file_checked(&it.full_path) {
                        let act = match it.tag {
                            "+" => "add",
                            "-" => "delete",
                            _ => "edit",
                        };
                        out.push((it.full_path.clone(), act.to_string()));
                    }
                }
                if out.is_empty() && !self.p4_select_all_mode {
                    for p in &self.p4_checked_files {
                        out.push((p.clone(), "edit".to_string()));
                    }
                }
                out
            }
            2 => self
                .p4_visible_items
                .iter()
                .map(|it| {
                    let act = match it.tag {
                        "+" => "add",
                        "-" => "delete",
                        _ => "edit",
                    };
                    (it.full_path.clone(), act.to_string())
                })
                .collect(),
            _ => {
                if let Some(ref snap) = self.p4_snapshot {
                    snap.opened
                        .iter()
                        .map(|o| (o.depot_path.clone(), o.action.clone()))
                        .collect()
                } else {
                    Vec::new()
                }
            }
        };

        if pairs.len() <= 500 {
            self.p4_preview_loading = false;
            self.p4_preview_items = vcs_p4::inspect_paths_upload_guards(&ws_root, &pairs);
            self.p4_submit_selected.clear();
            for g in &self.p4_preview_items {
                if g.level != vcs_p4::UploadGuardLevel::HardBlock {
                    self.p4_submit_selected.insert(g.depot_path.clone());
                }
            }
            self.p4_preview_rev = self.p4_preview_rev.wrapping_add(1);
        } else {
            self.p4_preview_loading = true;
            self.p4_preview_items.clear();
            self.p4_submit_selected.clear();
            self.p4_preview_rev = self.p4_preview_rev.wrapping_add(1);
            let tx = self.tx.clone();
            thread::spawn(move || {
                let items = vcs_p4::inspect_paths_upload_guards(&ws_root, &pairs);
                let _ = tx.send(WorkerMsg::P4PreviewLoaded(source, items));
            });
        }
    }

    pub fn open_p4_upload_preview(&mut self, dry_run: bool) {
        let initial_source = if self.has_any_p4_checked() {
            1
        } else if dry_run && !self.p4_visible_items.is_empty() {
            2
        } else if self
            .p4_snapshot
            .as_ref()
            .map(|s| !s.opened.is_empty())
            .unwrap_or(false)
        {
            0
        } else {
            2
        };
        self.reload_p4_preview_source(initial_source);
        self.p4_preview_is_dry_run_source = dry_run;
        self.p4_modal_tab = 0;
        self.p4_submit_confirmed_warning = false;
        self.p4_submit_allow_large = false;
        let summary = self.p4_submit_summary.trim().to_string();
        let desc = self.p4_submit_desc.trim().to_string();
        if !summary.is_empty() {
            if desc.is_empty() {
                self.p4_submit_desc = summary;
            } else if !desc.starts_with(&summary) {
                self.p4_submit_desc = format!("{summary}\n\n{desc}");
            }
        } else if desc.is_empty() {
            self.p4_submit_desc = self.build_smart_cl_summary();
        }
        self.p4_confirm = Some(P4ConfirmAction::Submit);
        self.check_p4_submit_conflicts();
        self.check_p4_upload_locks();
        if self.p4_benchmark.is_none() {
            self.run_p4_network_benchmark();
        }
    }

    pub fn simulate_batches_to_console(&mut self, desc: &str, batches: &[vcs_p4::UploadBatch]) {
        self.console_open = true;
        let total_files: usize = batches.iter().map(|b| b.files.len()).sum();
        let total_bytes: u64 = batches.iter().map(|b| b.total_bytes).sum();
        let speed_mb_s = match &self.p4_benchmark {
            Some(Ok(b)) => {
                if self.p4_use_parallel {
                    b.parallel_mb_s
                } else {
                    b.single_mb_s
                }
            }
            _ => 15.0,
        };
        let total_eta = vcs_p4::format_eta_hm(vcs_p4::estimate_upload_secs(
            total_files,
            total_bytes,
            batches.len(),
            speed_mb_s,
        ));
        let mut dry_lines = Vec::new();
        let header = format!(
            "[DRY-RUN] {} phase(s), {} file(s), {} • {:.1} MB/s • Est. ETA {total_eta}",
            batches.len(),
            total_files,
            vcs_p4::format_size_bytes(total_bytes),
            speed_mb_s
        );
        dry_lines.push(header.clone());
        self.push_console_log(ConsoleLogLevel::Info, header);
        self.push_console_log(ConsoleLogLevel::Info, format!("[DRY-RUN] Description: {}", desc.trim()));
        for b in batches {
            let eta = vcs_p4::format_eta_hm(vcs_p4::estimate_upload_secs(
                b.files.len(),
                b.total_bytes,
                1,
                speed_mb_s,
            ));
            let par = if self.p4_use_parallel { " --parallel=threads=4" } else { "" };
            let line = format!(
                "Phase {}/{} — {} | {} files (+{} M{} -{}) | {} | ETA ~{} | p4 -x <list> reopen & submit{par}",
                b.index,
                b.total,
                b.label,
                b.files.len(),
                b.add_count,
                b.edit_count,
                b.delete_count,
                vcs_p4::format_size_bytes(b.total_bytes),
                eta
            );
            dry_lines.push(line.clone());
            self.push_console_log(ConsoleLogLevel::Cmd, format!("[DRY-RUN] {line}"));
        }
        self.p4_dry_run_lines = dry_lines;
        self.push_console_log(
            ConsoleLogLevel::Ok,
            "[DRY-RUN] Simulation complete. Zero changes were sent to the Perforce depot.",
        );
    }

    pub fn check_p4_upload_locks(&mut self) {
        if self.p4_lock_check_busy {
            return;
        }
        self.p4_lock_check_busy = true;
        let stream = self
            .p4_snapshot
            .as_ref()
            .and_then(|s| s.info.get("Client stream").cloned())
            .unwrap_or_default();
        let cfg = self.p4_config.clone();
        let tx = self.tx.clone();
        thread::spawn(move || {
            let (opened, _clients, _err) = vcs_p4::read_team_activity(&cfg, &stream);
            let locked: Vec<String> = opened
                .into_iter()
                .filter(|o| o.locked)
                .map(|o| format!("{} ({})", o.depot_path, o.user_client))
                .collect();
            let _ = tx.send(WorkerMsg::P4LockCheckDone(locked));
        });
    }

    pub fn run_p4_batched_shelve(
        &mut self,
        desc: String,
        batches: Vec<vcs_p4::UploadBatch>,
        start_idx: usize,
        existing_cls: Vec<String>,
    ) {
        if !self.p4_dev_mode {
            let msg = "Blocked: Read-Only mode is active. Switch to Write mode first.".to_string();
            self.push_console_log(ConsoleLogLevel::Warn, format!("[RO BLOCKED] p4 shelve — {msg}"));
            self.status_banner = msg;
            return;
        }
        if batches.is_empty() {
            return;
        }
        let total_files: usize = batches.iter().map(|b| b.files.len()).sum();
        let total_bytes: u64 = batches.iter().map(|b| b.total_bytes).sum();
        let total_batches = batches.len();
        let q = SavedUploadQueue {
            is_shelve: true,
            description: desc.clone(),
            use_parallel: self.p4_use_parallel,
            batches: batches.clone(),
            next_phase_idx: start_idx,
            shelved_cls: existing_cls.clone(),
        };
        save_upload_queue(&q);
        self.p4_saved_queue = Some(q);

        self.p4_write_busy = true;
        self.console_open = true;
        self.p4_batch_started_at = Some(Instant::now());
        self.p4_failed_batches = None;
        self.p4_batch_cancel.store(false, Ordering::Relaxed);
        self.p4_batch_progress = Some((start_idx, total_batches, 0, total_files, 0, total_bytes));
        self.push_console_log(
            ConsoleLogLevel::Info,
            format!(
                "Starting draft shelve from Phase {}/{total_batches}: {total_files} files ({})...",
                start_idx + 1,
                vcs_p4::format_size_bytes(total_bytes)
            ),
        );

        let cfg = self.p4_config.clone();
        let dev = self.p4_dev_mode;
        let use_parallel = self.p4_use_parallel;
        let cancel = Arc::clone(&self.p4_batch_cancel);
        let tx = self.tx.clone();
        thread::spawn(move || {
            let tx_log = tx.clone();
            let tx_prog = tx.clone();
            let res = vcs_p4::p4_shelve_batched_streaming(
                &cfg,
                dev,
                &desc,
                &batches,
                start_idx,
                use_parallel,
                &cancel,
                move |lvl, msg| {
                    let _ = tx_log.send(WorkerMsg::ConsoleLine(ConsoleLogEntry {
                        time: current_hms(),
                        level: console_level_from_str(lvl),
                        text: msg,
                    }));
                },
                move |bd, tb, fd, tf, byd, tby, cl_num| {
                    let _ = tx_prog.send(WorkerMsg::P4ShelveBatchProgress {
                        batch_done: bd,
                        total_batches: tb,
                        files_done: fd,
                        total_files: tf,
                        bytes_done: byd,
                        total_bytes: tby,
                        cl_num,
                    });
                },
            );
            match res {
                Ok(mut new_cls) => {
                    let mut all_cls = existing_cls;
                    all_cls.append(&mut new_cls);
                    let _ = tx.send(WorkerMsg::P4ShelveDone(all_cls));
                }
                Err((failed_idx, mut new_cls, error)) => {
                    let mut all_cls = existing_cls;
                    all_cls.append(&mut new_cls);
                    let q_err = SavedUploadQueue {
                        is_shelve: true,
                        description: desc.clone(),
                        use_parallel,
                        batches: batches.clone(),
                        next_phase_idx: failed_idx,
                        shelved_cls: all_cls,
                    };
                    save_upload_queue(&q_err);
                    let _ = tx.send(WorkerMsg::P4BatchFailed {
                        desc,
                        batches,
                        failed_idx,
                        error,
                    });
                }
            }
        });
    }

    pub fn run_p4_publish_shelved(&mut self, cls: Vec<String>) {
        if !self.p4_dev_mode {
            let msg = "Blocked: Read-Only mode is active. Switch to Write mode first.".to_string();
            self.push_console_log(ConsoleLogLevel::Warn, format!("[RO BLOCKED] p4 submit -e — {msg}"));
            self.status_banner = msg;
            return;
        }
        self.p4_write_busy = true;
        self.console_open = true;
        self.p4_batch_cancel.store(false, Ordering::Relaxed);
        self.push_console_log(
            ConsoleLogLevel::Info,
            format!("Publishing {} shelved changelist(s) to depot...", cls.len()),
        );
        let cfg = self.p4_config.clone();
        let dev = self.p4_dev_mode;
        let cancel = Arc::clone(&self.p4_batch_cancel);
        let tx = self.tx.clone();
        thread::spawn(move || {
            let tx_log = tx.clone();
            let res = vcs_p4::p4_submit_shelved_cls(&cfg, dev, &cls, &cancel, move |lvl, msg| {
                let _ = tx_log.send(WorkerMsg::ConsoleLine(ConsoleLogEntry {
                    time: current_hms(),
                    level: console_level_from_str(lvl),
                    text: msg,
                }));
            });
            match res {
                Ok(out) => {
                    clear_upload_queue();
                    let _ = tx.send(WorkerMsg::P4WriteDone("p4 submit -e (publish)".into(), Ok(out)));
                }
                Err((_, e)) => {
                    let _ = tx.send(WorkerMsg::P4WriteDone("p4 submit -e (publish)".into(), Err(e)));
                }
            }
        });
    }

    pub fn run_p4_batched_submit(&mut self, desc: String, batches: Vec<vcs_p4::UploadBatch>, start_idx: usize) {
        if !self.p4_dev_mode {
            let msg = "Blocked: Read-Only mode is active. Switch to Write mode first.".to_string();
            self.push_console_log(ConsoleLogLevel::Warn, format!("[RO BLOCKED] p4 submit — {msg}"));
            self.status_banner = msg;
            return;
        }
        if batches.is_empty() {
            self.push_console_log(ConsoleLogLevel::Warn, "No upload phases to submit.");
            return;
        }
        let total_files: usize = batches.iter().map(|b| b.files.len()).sum();
        let total_bytes: u64 = batches.iter().map(|b| b.total_bytes).sum();
        let total_batches = batches.len();
        let files_done: usize = batches.iter().take(start_idx).map(|b| b.files.len()).sum();
        let bytes_done: u64 = batches.iter().take(start_idx).map(|b| b.total_bytes).sum();

        self.p4_write_busy = true;
        self.console_open = true;
        self.p4_batch_started_at = Some(Instant::now());
        self.p4_failed_batches = None;
        self.p4_batch_cancel.store(false, Ordering::Relaxed);
        self.p4_batch_progress = Some((start_idx, total_batches, files_done, total_files, bytes_done, total_bytes));
        self.push_console_log(
            ConsoleLogLevel::Info,
            format!(
                "Starting upload from Phase {}/{total_batches}: {total_files} files ({})...",
                start_idx + 1,
                vcs_p4::format_size_bytes(total_bytes)
            ),
        );
        self.status_banner = format!("Uploading {total_files} file(s) across {total_batches} phase(s)...");

        let cfg = self.p4_config.clone();
        let dev = self.p4_dev_mode;
        let use_parallel = self.p4_use_parallel;
        let cancel = Arc::clone(&self.p4_batch_cancel);
        let tx = self.tx.clone();
        thread::spawn(move || {
            let tx_log = tx.clone();
            let tx_prog = tx.clone();
            let res = vcs_p4::p4_submit_batched_streaming(
                &cfg,
                dev,
                &desc,
                &batches,
                start_idx,
                use_parallel,
                &cancel,
                move |lvl, msg| {
                    let _ = tx_log.send(WorkerMsg::ConsoleLine(ConsoleLogEntry {
                        time: current_hms(),
                        level: console_level_from_str(lvl),
                        text: msg,
                    }));
                },
                move |bd, tb, fd, tf, byd, tby| {
                    let _ = tx_prog.send(WorkerMsg::BatchProgress {
                        batch_done: bd,
                        total_batches: tb,
                        files_done: fd,
                        total_files: tf,
                        bytes_done: byd,
                        total_bytes: tby,
                    });
                },
            );
            match res {
                Ok(out) => {
                    let _ = tx.send(WorkerMsg::P4WriteDone("p4 batch submit".into(), Ok(out)));
                }
                Err((failed_idx, error)) => {
                    let _ = tx.send(WorkerMsg::P4BatchFailed {
                        desc,
                        batches,
                        failed_idx,
                        error,
                    });
                }
            }
        });
    }

    pub fn poll_ai_submit_request(&mut self) {
        let should_poll = self
            .last_ai_req_poll
            .map(|t| t.elapsed() >= std::time::Duration::from_millis(500))
            .unwrap_or(true);
        if !should_poll {
            return;
        }
        self.last_ai_req_poll = Some(Instant::now());
        let Some(path) = ai_submit_request_path() else {
            return;
        };
        if !path.exists() {
            return;
        }
        let Ok(raw) = std::fs::read_to_string(&path) else {
            return;
        };
        let _ = std::fs::remove_file(&path);
        let Ok(req) = serde_json::from_str::<AiSubmitRequest>(&raw) else {
            self.push_console_log(ConsoleLogLevel::Err, "[AI] Failed to parse ai_submit_request.json");
            return;
        };
        self.page = Page::Perforce;
        self.p4_tab = P4SubTab::Pending;
        self.p4_dev_mode = true;
        self.p4_submit_desc = req.description;
        self.p4_batch_size = req.batch_size.clamp(10, 5000);
        self.p4_auto_batch = req.auto_batch;
        self.p4_ai_submit_note = if req.ai_note.trim().is_empty() {
            Some("Prepared by AI via MCP — review the file list and phases before uploading.".to_string())
        } else {
            Some(req.ai_note)
        };
        if !req.files.is_empty() {
            self.p4_submit_selected.clear();
            for f in req.files {
                self.p4_submit_selected.insert(f);
            }
        }
        self.console_open = true;
        self.push_console_log(
            ConsoleLogLevel::Info,
            format!("[AI] Submit request '{}' received — opening Review Modal.", req.id),
        );
        if self.p4_snapshot.is_none() {
            self.refresh_p4();
        }
        self.open_p4_upload_preview(false);
    }


}
