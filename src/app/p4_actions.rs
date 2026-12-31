use super::*;

impl VersioningApp {
    pub fn sync_p4_filter_to_folder(&mut self, rel_folder: Option<&str>) {
        self.p4_target = ScopeTarget::All;
        self.p4_game_only = false;
        if let Some(rel) = rel_folder {
            let norm = rel.trim().trim_matches('/').replace('\\', "/");
            if norm.is_empty() {
                self.p4_active_scope.clear();
                self.p4_active_sub_scope.clear();
                self.p4_files_search.clear();
            } else {
                let parts: Vec<&str> = norm.split('/').filter(|p| !p.is_empty()).collect();
                self.p4_active_scope = parts.first().map(|s| (*s).to_string()).unwrap_or_default();
                self.p4_active_sub_scope = parts.get(1).map(|s| (*s).to_string()).unwrap_or_default();
                if parts.len() >= 3 {
                    self.p4_files_search = format!("{norm}/");
                } else {
                    self.p4_files_search.clear();
                }
            }
        } else {
            self.p4_active_scope.clear();
            self.p4_active_sub_scope.clear();
            self.p4_files_search.clear();
        }
        self.p4_cache_dirty = true;
    }

    pub fn open_p4_folder_drill(&mut self, dir: PathBuf) {
        let ws = PathBuf::from(self.p4_config.workspace_dir.trim());
        let same_root = dir.to_string_lossy().trim_end_matches(&['\\', '/'][..])
            .eq_ignore_ascii_case(ws.to_string_lossy().trim_end_matches(&['\\', '/'][..]));
        if same_root {
            self.p4_folder_drill_path = None;
            self.p4_storage_search.clear();
            self.p4_storage_filter = 0;
            self.sync_p4_filter_to_folder(None);
            return;
        }
        let rel = dir
            .strip_prefix(&ws)
            .map(|r| r.to_string_lossy().replace('\\', "/"))
            .unwrap_or_else(|_| dir.to_string_lossy().replace('\\', "/"));
        self.sync_p4_filter_to_folder(Some(&rel));
        self.p4_folder_drill_path = Some(dir.clone());
        self.p4_storage_search.clear();
        self.p4_storage_filter = 0;
        if self.p4_folder_drill_cache.contains_key(&dir) {
            return;
        }
        self.p4_folder_drill_busy = true;
        self.storage_scan_done.store(0, Ordering::Relaxed);
        self.storage_scan_total.store(0, Ordering::Relaxed);
        self.storage_scan_started = Some(Instant::now());
        let done = Arc::clone(&self.storage_scan_done);
        let total = Arc::clone(&self.storage_scan_total);
        let tx = self.tx.clone();
        thread::spawn(move || {
            let stats = vcs_p4::scan_directory_breakdown_progress(&dir, &ws, &done, &total);
            let _ = tx.send(WorkerMsg::P4FolderDrillDone(dir, stats));
        });
    }

    pub fn refresh_p4_folder_drill(&mut self) {
        if let Some(dir) = self.p4_folder_drill_path.clone() {
            self.p4_folder_drill_cache.remove(&dir);
            self.open_p4_folder_drill(dir);
        } else {
            self.refresh_p4_health();
        }
    }

    pub fn jump_p4_code_review_folder(&mut self, rel_folder: &str) {
        self.p4_show_storage_panel = false;
        self.p4_tab = P4SubTab::Pending;
        self.sync_p4_filter_to_folder(Some(rel_folder));
    }

    pub fn refresh_p4(&mut self) {
        self.save_config();
        self.detect_p4_game_dirs();
        self.p4_busy = true;
        self.status_banner = "Querying Perforce...".into();
        let cfg = self.p4_config.clone();
        let tx = self.tx.clone();
        thread::spawn(move || {
            let snap = vcs_p4::read_snapshot(&cfg);
            let _ = tx.send(WorkerMsg::P4Done(snap));
        });
    }

    pub fn login_p4(&mut self) {
        self.save_config();
        self.p4_busy = true;
        self.p4_login_msg = None;
        self.status_banner = "Logging into Perforce...".into();
        let cfg = self.p4_config.clone();
        let pw = std::mem::take(&mut self.p4_password);
        let tx = self.tx.clone();
        thread::spawn(move || {
            let res = vcs_p4::login(&cfg, &pw);
            let _ = tx.send(WorkerMsg::P4LoginDone(res));
        });
    }

    pub fn try_load_cached_p4(&mut self) -> bool {
        let ws = self.p4_config.workspace_dir.trim().to_string();
        if ws.is_empty() {
            return false;
        }
        if self.p4_cache_loading {
            return true;
        }
        let key = p4_cache_key(&ws, &self.p4_config.client, self.p4_target, self.p4_code_only);
        self.detect_p4_game_dirs();
        if self.p4_storage_stats.is_empty() {
            if let Some(st) = load_storage_cache(&ws) {
                self.p4_storage_stats = st;
            }
        }
        let Some(p) = scan_cache_path(&key) else {
            return false;
        };
        if !p.is_file() {
            return false;
        }
        self.p4_cache_loading = true;
        self.p4_status_error = None;
        self.status_banner = "Loading P4 cache...".into();
        let tx = self.tx.clone();
        thread::spawn(move || {
            let lines = load_p4_scan_cache(&key).unwrap_or_default();
            let _ = tx.send(WorkerMsg::P4CacheLoaded(lines));
        });
        true
    }


    pub fn scan_p4_silent(&mut self) {
        if self.p4_status_busy
            || self.p4_silent_busy
            || self.p4_config.workspace_dir.trim().is_empty()
        {
            return;
        }
        self.p4_silent_busy = true;
        self.p4_status_started = Some(Instant::now());
        self.p4_initial_synced = true;
        self.last_p4_sync = Instant::now();
        self.p4_status_done_tasks.store(0, Ordering::Relaxed);
        self.p4_status_total_tasks.store(4, Ordering::Relaxed);
        let done = Arc::clone(&self.p4_status_done_tasks);
        let total = Arc::clone(&self.p4_status_total_tasks);
        let cfg = self.p4_config.clone();
        let code_only = self.p4_code_only;
        let scope_dir = match self.p4_target {
            ScopeTarget::Project => {
                let ws = std::path::Path::new(self.p4_config.workspace_dir.trim());
                std::fs::read_dir(ws)
                    .ok()
                    .into_iter()
                    .flatten()
                    .flatten()
                    .find(|e| {
                        let p = e.path();
                        p.is_dir()
                            && std::fs::read_dir(&p)
                                .ok()
                                .into_iter()
                                .flatten()
                                .flatten()
                                .any(|sub| {
                                    sub.path()
                                        .extension()
                                        .and_then(|x| x.to_str())
                                        .map(|x| x.eq_ignore_ascii_case("uproject"))
                                        .unwrap_or(false)
                                })
                    })
                    .map(|e| e.path().to_string_lossy().to_string())
            }
            ScopeTarget::Engine => {
                let eng = std::path::Path::new(self.p4_config.workspace_dir.trim()).join("Engine");
                if eng.is_dir() {
                    Some(eng.to_string_lossy().to_string())
                } else {
                    None
                }
            }
            ScopeTarget::All => None,
        };
        let key = p4_cache_key(&cfg.workspace_dir, &cfg.client, self.p4_target, code_only);
        let tx = self.tx.clone();
        thread::spawn(move || {
            let cancel = std::sync::atomic::AtomicBool::new(false);
            let collected = std::sync::Mutex::new(Vec::new());
            let res = vcs_p4::stream_status_lines(
                &cfg,
                scope_dir.as_deref(),
                code_only,
                &cancel,
                &done,
                &total,
                |line| {
                    if let Ok(mut g) = collected.lock() {
                        if g.len() < 250_000 {
                            g.push(line);
                        }
                    }
                },
            );
            if res.is_ok() {
                let lines = collected.into_inner().unwrap_or_default();
                let _ = tx.send(WorkerMsg::P4SilentDone(key, lines));
            } else {
                let _ = tx.send(WorkerMsg::P4SilentDone(key, Vec::new()));
            }
        });
    }

    pub fn build_smart_cl_summary(&self) -> String {
        let Some(ref snap) = self.p4_snapshot else {
            return String::new();
        };
        if snap.opened.is_empty() {
            return String::new();
        }
        let mut counts: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
        for o in &snap.opened {
            let p = o.depot_path.trim_start_matches("//");
            let mut segs = p.split('/').skip(2);
            let a = segs.next().unwrap_or("");
            let b = segs.next().unwrap_or("");
            let group = if !a.is_empty() && !b.is_empty() {
                format!("{a}/{b}")
            } else if !a.is_empty() {
                a.to_string()
            } else {
                "root".to_string()
            };
            *counts.entry(group).or_insert(0) += 1;
        }
        let parts: Vec<String> = counts
            .into_iter()
            .take(5)
            .map(|(g, c)| format!("[{g}] {c}"))
            .collect();
        format!("Update {}", parts.join(", "))
    }

    pub fn scan_p4_changed_force(&mut self) {
        self.scan_p4_changed_inner(true);
    }

    pub fn scan_p4_changed(&mut self) {
        self.scan_p4_changed_inner(false);
    }

    fn scan_p4_changed_inner(&mut self, force: bool) {
        if !force && self.p4_status_lines.is_empty() && self.try_load_cached_p4() {
            return;
        }
        if !self.p4_status_lines.is_empty() && !self.p4_status_busy && !self.p4_silent_busy {
            self.status_banner = "Refreshing P4 (cache active)...".into();
            self.scan_p4_silent();
            return;
        }
        self.p4_status_cancel.store(true, Ordering::Relaxed);
        let cancel = Arc::new(std::sync::atomic::AtomicBool::new(false));
        self.p4_status_cancel = Arc::clone(&cancel);
        self.p4_status_job_id += 1;
        let job_id = self.p4_status_job_id;
        self.p4_status_done_tasks.store(0, Ordering::Relaxed);
        self.p4_status_total_tasks.store(0, Ordering::Relaxed);
        let done_tasks = Arc::clone(&self.p4_status_done_tasks);
        let total_tasks = Arc::clone(&self.p4_status_total_tasks);
        let code_only = self.p4_code_only;
        self.p4_status_busy = true;
        self.p4_status_started = Some(Instant::now());
        self.p4_status_lines.clear();
        self.p4_file_size_cache.clear();
        self.p4_status_error = None;
        self.status_banner = "Streaming P4 changes...".into();
        let cfg = self.p4_config.clone();
        let tx = self.tx.clone();
        let scope_dir = match self.p4_target {
            ScopeTarget::Project => {
                let ws = std::path::Path::new(self.p4_config.workspace_dir.trim());
                std::fs::read_dir(ws)
                    .ok()
                    .into_iter()
                    .flatten()
                    .flatten()
                    .find(|e| {
                        let p = e.path();
                        p.is_dir()
                            && std::fs::read_dir(&p)
                                .ok()
                                .into_iter()
                                .flatten()
                                .flatten()
                                .any(|sub| {
                                    sub.path()
                                        .extension()
                                        .and_then(|x| x.to_str())
                                        .map(|x| x.eq_ignore_ascii_case("uproject"))
                                        .unwrap_or(false)
                                })
                    })
                    .map(|e| e.path().to_string_lossy().to_string())
            }
            ScopeTarget::Engine => {
                let eng = std::path::Path::new(self.p4_config.workspace_dir.trim()).join("Engine");
                if eng.is_dir() {
                    Some(eng.to_string_lossy().to_string())
                } else {
                    None
                }
            }
            ScopeTarget::All => {
                if self.p4_browse_dir.trim().is_empty()
                    || self.p4_browse_dir.trim().eq_ignore_ascii_case(self.p4_config.workspace_dir.trim())
                {
                    None
                } else {
                    Some(self.p4_browse_dir.clone())
                }
            }
        };
        self.p4_scan_scope_label = if let Some(ref sd) = scope_dir {
            sd.clone()
        } else if let Some(stream) = self
            .p4_snapshot
            .as_ref()
            .and_then(|s| s.info.get("Client stream"))
        {
            format!("WKS {stream}")
        } else {
            self.p4_config.client.clone()
        };
        thread::spawn(move || {
            let res = vcs_p4::stream_status_lines(
                &cfg,
                scope_dir.as_deref(),
                code_only,
                &cancel,
                &done_tasks,
                &total_tasks,
                |line| {
                    let _ = tx.send(WorkerMsg::P4StatusLine(job_id, line));
                },
            );
            let _ = tx.send(WorkerMsg::P4StatusDone(job_id, res));
        });
    }

    pub fn cancel_p4_scan(&mut self) {
        if !self.p4_status_lines.is_empty() && !self.p4_status_busy && !self.p4_silent_busy {
            self.status_banner = "Refreshing P4 (cache active)...".into();
            self.scan_p4_silent();
            return;
        }
        self.p4_status_cancel.store(true, Ordering::Relaxed);
        self.status_banner = "Stopping P4 scan...".into();
    }

    pub fn open_inline_editor(&mut self, path: PathBuf) {
        self.inline_edit_error = None;
        match std::fs::read_to_string(&path) {
            Ok(content) => {
                self.inline_edit_buf = content;
                self.inline_edit_readonly = std::fs::metadata(&path)
                    .map(|m| m.permissions().readonly())
                    .unwrap_or(false);
                self.inline_edit_dirty = false;
                self.inline_edit_path = Some(path);
            }
            Err(e) => {
                self.inline_edit_buf.clear();
                self.inline_edit_dirty = false;
                self.inline_edit_error = Some(format!("Cannot read {}: {e}", path.display()));
                self.inline_edit_path = Some(path);
            }
        }
    }

    pub fn save_inline_editor(&mut self, is_p4: bool) {
        let Some(path) = self.inline_edit_path.clone() else {
            return;
        };
        if is_p4 && !self.p4_dev_mode {
            self.inline_edit_error = Some("Read-Only mode active. Switch to DEV mode to save.".into());
            return;
        }
        if is_p4 && self.inline_edit_readonly {
            let ps = path.to_string_lossy().to_string();
            if let Err(e) = vcs_p4::p4_edit(&self.p4_config, self.p4_dev_mode, &ps) {
                self.inline_edit_error = Some(format!("Auto p4 edit failed: {e}"));
                return;
            }
            self.inline_edit_readonly = false;
        }
        let prev_text = std::fs::read_to_string(&path).ok();
        match std::fs::write(&path, &self.inline_edit_buf) {
            Ok(()) => {
                let ws_root = if is_p4 {
                    self.p4_config.workspace_dir.trim().to_string()
                } else {
                    self.left_path.trim().to_string()
                };
                let rel_log = path
                    .strip_prefix(std::path::Path::new(&ws_root))
                    .unwrap_or(&path)
                    .to_string_lossy()
                    .replace('\\', "/");
                let diff_txt = prev_text.map(|old| {
                    compare::diff_strings(&rel_log, &old, &self.inline_edit_buf, 3).unified
                });
                let active_user = if self.p4_config.user.trim().is_empty() {
                    std::env::var("USERNAME").unwrap_or_else(|_| "local".to_string())
                } else {
                    self.p4_config.user.trim().to_string()
                };
                crate::activity_db::record_edit_async(
                    crate::activity_db::normalize_project_root(&ws_root),
                    rel_log,
                    "inline_save",
                    "inline_editor",
                    active_user,
                    self.inline_edit_buf.len() as u64,
                    "Saved via inline editor".into(),
                    diff_txt,
                );
                self.inline_edit_dirty = false;
                self.inline_edit_readonly = false;
                self.inline_edit_error = None;
                self.status_banner = format!("Saved {}", path.display());
                if is_p4 {
                    if let Some(f) = self.selected_p4_file.clone() {
                        self.load_p4_diff(f);
                        self.p4_right_tab = P4RightTab::Edit;
                    }
                } else if let Some(f) = self.selected_compare_file.clone() {
                    let was_edit = self.compare_edit_mode;
                    self.load_compare_diff(f);
                    self.compare_edit_mode = was_edit;
                }
            }
            Err(e) => {
                self.inline_edit_error = Some(format!("Save failed: {e}"));
            }
        }
    }

    pub fn load_p4_diff(&mut self, depot_path: String) {
        self.p4_show_storage_panel = false;
        let same_file = self.selected_p4_file.as_deref() == Some(depot_path.as_str());
        self.selected_p4_file = Some(depot_path.clone());
        self.current_hunk_idx = 0;
        self.pending_diff_scroll_y = Some(0.0);
        self.p4_file_diff = None;
        self.p4_diff_error = None;
        self.p4_diff_busy = true;
        self.p4_file_meta = None;
        self.p4_file_history.clear();
        self.p4_file_annotate.clear();
        if !same_file {
            self.p4_right_tab = P4RightTab::Diff;
            self.inline_edit_dirty = false;
            self.inline_edit_path = None;
        }
        self.status_banner = format!("P4 diff: {depot_path}...");
        let cfg = self.p4_config.clone();
        let cfg_meta = self.p4_config.clone();
        let dp_meta = depot_path.clone();
        let tx = self.tx.clone();
        let tx_meta = self.tx.clone();
        thread::spawn(move || {
            let res = vcs_p4::read_opened_before_after(&cfg, &depot_path)
                .map(|(before, after)| compare::diff_strings(&depot_path, &before, &after, 3));
            let _ = tx.send(WorkerMsg::P4DiffDone(depot_path, res));
        });
        thread::spawn(move || {
            let meta = vcs_p4::read_file_meta(&cfg_meta, &dp_meta).ok();
            let history = vcs_p4::read_file_history(&cfg_meta, &dp_meta, 30).unwrap_or_default();
            let _ = tx_meta.send(WorkerMsg::P4FileMetaDone(dp_meta, meta, history));
        });
    }

    pub fn load_p4_cl_file_diff(&mut self, depot_path: String, rev: usize) {
        let label = format!("{depot_path}#{rev}");
        self.selected_p4_file = Some(label.clone());
        self.current_hunk_idx = 0;
        self.pending_diff_scroll_y = Some(0.0);
        self.p4_file_diff = None;
        self.p4_diff_error = None;
        self.p4_diff_busy = true;
        self.p4_file_meta = None;
        self.p4_file_history.clear();
        self.p4_file_annotate.clear();
        self.p4_right_tab = P4RightTab::Diff;
        self.status_banner = format!("P4 depot diff: {label}...");
        let cfg = self.p4_config.clone();
        let cfg_meta = self.p4_config.clone();
        let dp_meta = depot_path.clone();
        let tx = self.tx.clone();
        let tx_meta = self.tx.clone();
        thread::spawn(move || {
            let res = vcs_p4::read_cl_file_before_after(&cfg, &depot_path, rev)
                .map(|(before, after)| compare::diff_strings(&label, &before, &after, 3));
            let _ = tx.send(WorkerMsg::P4DiffDone(label, res));
        });
        thread::spawn(move || {
            let meta = vcs_p4::read_file_meta(&cfg_meta, &dp_meta).ok();
            let history = vcs_p4::read_file_history(&cfg_meta, &dp_meta, 30).unwrap_or_default();
            let _ = tx_meta.send(WorkerMsg::P4FileMetaDone(dp_meta, meta, history));
        });
    }

    pub fn load_p4_depot(&mut self, prefix: String) {
        let clean = prefix.trim().to_string();
        self.p4_depot_dir = clean.clone();
        self.p4_depot_busy = true;
        self.p4_depot_error = None;
        let cfg = self.p4_config.clone();
        let tx = self.tx.clone();
        thread::spawn(move || {
            let res = vcs_p4::list_depot_entries(&cfg, &clean);
            let _ = tx.send(WorkerMsg::P4DepotDone(clean, res));
        });
    }

    pub fn load_p4_annotate(&mut self, path: String) {
        self.p4_annotate_busy = true;
        self.p4_file_annotate.clear();
        let cfg = self.p4_config.clone();
        let tx = self.tx.clone();
        thread::spawn(move || {
            let res = vcs_p4::read_file_annotate(&cfg, &path);
            let _ = tx.send(WorkerMsg::P4AnnotateDone(path, res));
        });
    }

    pub fn load_p4_team(&mut self) {
        self.p4_team_busy = true;
        self.p4_team_error = None;
        let stream = self
            .p4_snapshot
            .as_ref()
            .and_then(|s| s.info.get("Client stream").cloned())
            .unwrap_or_else(|| self.p4_depot_dir.clone());
        let cfg = self.p4_config.clone();
        let tx = self.tx.clone();
        thread::spawn(move || {
            let (opened, clients, err) = vcs_p4::read_team_activity(&cfg, &stream);
            let _ = tx.send(WorkerMsg::P4TeamDone(opened, clients, err));
        });
    }

    pub fn preview_p4_sync(&mut self, scope: String) {
        self.p4_write_busy = true;
        self.status_banner = "Previewing p4 sync -n...".into();
        let cfg = self.p4_config.clone();
        let tx = self.tx.clone();
        thread::spawn(move || {
            let res = vcs_p4::preview_sync(&cfg, &scope);
            let _ = tx.send(WorkerMsg::P4PreviewDone("sync".into(), scope, res));
        });
    }

    pub fn preview_p4_reconcile(&mut self, scope: String) {
        self.p4_write_busy = true;
        self.status_banner = "Previewing p4 reconcile -n...".into();
        let cfg = self.p4_config.clone();
        let tx = self.tx.clone();
        thread::spawn(move || {
            let res = vcs_p4::preview_reconcile(&cfg, &scope);
            let _ = tx.send(WorkerMsg::P4PreviewDone("reconcile".into(), scope, res));
        });
    }

    pub fn preview_p4_resolve(&mut self, scope: String) {
        self.p4_write_busy = true;
        self.status_banner = "Checking p4 resolve -n...".into();
        let cfg = self.p4_config.clone();
        let tx = self.tx.clone();
        thread::spawn(move || {
            let res = vcs_p4::preview_resolve(&cfg, &scope);
            let _ = tx.send(WorkerMsg::P4PreviewDone("resolve".into(), scope, res));
        });
    }

    pub fn check_p4_submit_conflicts(&mut self) {
        self.p4_submit_conflict_busy = true;
        self.p4_submit_conflicts = None;
        let cfg = self.p4_config.clone();
        let tx = self.tx.clone();
        thread::spawn(move || {
            let res = vcs_p4::preview_resolve(&cfg, "");
            let _ = tx.send(WorkerMsg::P4SubmitConflictDone(res));
        });
    }

    pub fn open_p4_submit_modal(&mut self) {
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
    }

    pub fn push_console_log(&mut self, level: ConsoleLogLevel, text: impl Into<String>) {
        let entry = ConsoleLogEntry {
            time: current_hms(),
            level,
            text: text.into(),
        };
        let tag = match entry.level {
            ConsoleLogLevel::Cmd => "CMD",
            ConsoleLogLevel::Info => "INFO",
            ConsoleLogLevel::Ok => "OK",
            ConsoleLogLevel::Warn => "WARN",
            ConsoleLogLevel::Err => "ERR",
        };
        if let Some(path) = live_console_log_path() {
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let too_big = std::fs::metadata(&path).map(|m| m.len() > 512 * 1024).unwrap_or(false);
            let mut opts = std::fs::OpenOptions::new();
            opts.create(true).write(true);
            if too_big {
                opts.truncate(true);
            } else {
                opts.append(true);
            }
            if let Ok(mut f) = opts.open(&path) {
                use std::io::Write;
                let _ = writeln!(f, "[{}] [{}] {}", entry.time, tag, entry.text);
            }
        }
        self.console_logs.push(entry);
        if self.console_logs.len() > 2000 {
            let drain = self.console_logs.len() - 2000;
            self.console_logs.drain(0..drain);
        }
    }


    pub fn run_p4_write(
        &mut self,
        label: String,
        op: impl FnOnce(vcs_p4::P4Config, bool) -> Result<String, String> + Send + 'static,
    ) {
        if !self.p4_dev_mode {
            let msg = "Blocked: Read-Only mode is active. Switch to Write mode first.".to_string();
            self.p4_action_log.insert(0, format!("[RO BLOCKED] {label}"));
            self.push_console_log(ConsoleLogLevel::Warn, format!("[RO BLOCKED] {label}"));
            self.status_banner = msg;
            return;
        }
        self.p4_write_busy = true;
        self.console_open = true;
        self.push_console_log(ConsoleLogLevel::Cmd, format!("{label}"));
        let low = label.to_ascii_lowercase();
        let act_kind = if low.contains("edit") {
            "p4_edit"
        } else if low.contains("delete") {
            "p4_delete"
        } else if low.contains("revert") {
            "p4_revert"
        } else if low.contains("sync") {
            "p4_sync"
        } else if low.contains("shelve") {
            "p4_shelve"
        } else if low.contains("submit") {
            "p4_submit"
        } else {
            "p4_action"
        };
        let active_user = if self.p4_config.user.trim().is_empty() {
            std::env::var("USERNAME").unwrap_or_else(|_| "local".to_string())
        } else {
            self.p4_config.user.trim().to_string()
        };
        crate::activity_db::record_edit_async(
            self.p4_config.workspace_dir.trim().to_string(),
            label.clone(),
            act_kind,
            "p4",
            active_user,
            0,
            label.clone(),
            None,
        );
        self.status_banner = format!("Running {label}...");
        let cfg = self.p4_config.clone();
        let dev = self.p4_dev_mode;
        let tx = self.tx.clone();
        thread::spawn(move || {
            let res = op(cfg, dev);
            let _ = tx.send(WorkerMsg::P4WriteDone(label, res));
        });
    }


    pub fn detect_p4_game_dirs(&mut self) {
        let ws = std::path::Path::new(self.p4_config.workspace_dir.trim());
        let mut found = Vec::new();
        if ws.is_dir() {
            if let Ok(rd) = std::fs::read_dir(ws) {
                for entry in rd.flatten() {
                    let p = entry.path();
                    if !p.is_dir() {
                        continue;
                    }
                    let has_uproject = std::fs::read_dir(&p)
                        .ok()
                        .into_iter()
                        .flatten()
                        .flatten()
                        .any(|sub| {
                            sub.path()
                                .extension()
                                .and_then(|x| x.to_str())
                                .map(|x| x.eq_ignore_ascii_case("uproject"))
                                .unwrap_or(false)
                        });
                    if has_uproject {
                        if let Some(name) = p.file_name().and_then(|n| n.to_str()) {
                            found.push(name.to_string());
                        }
                    }
                }
            }
        }
        found.sort();
        self.p4_detected_game_dirs = found;
    }

    pub fn load_p4_depot_node(&mut self, path: String) {
        let key = if path.trim().is_empty() || path.trim() == "/" || path.trim() == "//" {
            "//".to_string()
        } else {
            path.trim().trim_end_matches('/').to_string()
        };
        if self.p4_depot_loading_nodes.contains(&key) {
            return;
        }
        self.p4_depot_loading_nodes.insert(key.clone());
        let cfg = self.p4_config.clone();
        let tx = self.tx.clone();
        thread::spawn(move || {
            let res = vcs_p4::list_depot_entries(&cfg, &key);
            let _ = tx.send(WorkerMsg::P4DepotTreeNodeDone(key, res));
        });
    }

    pub fn load_p4_depot_activity(&mut self, path: String, is_dir: bool) {
        self.p4_depot_selected_node = Some((path.clone(), is_dir));
        self.p4_depot_activity_busy = true;
        let cfg = self.p4_config.clone();
        let tx = self.tx.clone();
        thread::spawn(move || {
            let act = vcs_p4::read_depot_node_activity(&cfg, &path, is_dir);
            let _ = tx.send(WorkerMsg::P4DepotActivityDone(act));
        });
    }

    pub fn init_p4_depot_tree(&mut self) {
        self.p4_depot_expanded.insert("//".to_string());
        self.load_p4_depot_node("//".to_string());
        if let Some(stream) = self
            .p4_snapshot
            .as_ref()
            .and_then(|s| s.info.get("Client stream").cloned())
        {
            let rest = stream.trim().trim_start_matches('/').trim_end_matches('/');
            let mut acc = String::from("/");
            for seg in rest.split('/').filter(|s| !s.is_empty()) {
                acc.push('/');
                acc.push_str(seg);
                self.p4_depot_expanded.insert(acc.clone());
                self.load_p4_depot_node(acc.clone());
            }
            if self.p4_depot_selected_node.is_none() {
                self.load_p4_depot_activity(acc, true);
            }
        }
    }

    pub fn local_log_project_sources(&self) -> Vec<(String, String, &'static str)> {
        let p4_root = crate::activity_db::normalize_project_root(&self.p4_config.workspace_dir);
        let local_l = crate::activity_db::normalize_project_root(&self.left_path);
        let local_r = crate::activity_db::normalize_project_root(&self.right_path);

        let stream_leaf = self
            .p4_snapshot
            .as_ref()
            .and_then(|s| s.info.get("Client stream"))
            .and_then(|st| st.trim_end_matches('/').rsplit('/').next())
            .filter(|s| !s.is_empty());

        let name_for = |root: &str, game_dirs: &[String], stream_opt: Option<&str>| -> String {
            let base = game_dirs
                .first()
                .map(|s| s.as_str())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| root.rsplit('/').next().unwrap_or(root));
            if let Some(st) = stream_opt {
                if !st.eq_ignore_ascii_case(base) {
                    return format!("{base} ({st})");
                }
            }
            base.to_string()
        };

        let mut sources = Vec::new();
        let mut p4_base = String::new();
        if !p4_root.is_empty() {
            let same_as_local = (!local_l.is_empty() && p4_root.eq_ignore_ascii_case(&local_l))
                || (!local_r.is_empty() && p4_root.eq_ignore_ascii_case(&local_r));
            let base = name_for(&p4_root, &self.p4_detected_game_dirs, None);
            p4_base = base.clone();
            let folder_leaf = p4_root.rsplit('/').next().unwrap_or(&p4_root);
            let label = if let Some(st) = stream_leaf {
                if st.eq_ignore_ascii_case(folder_leaf) {
                    st.to_string()
                } else {
                    format!("{folder_leaf} · {st}")
                }
            } else {
                base
            };
            let kind = if same_as_local { "P4+LOCAL" } else { "P4" };
            sources.push((p4_root.clone(), label, kind));
        }
        if !local_l.is_empty() && !p4_root.eq_ignore_ascii_case(&local_l) {
            let raw_name = name_for(&local_l, &self.detected_game_dirs, None);
            let folder_leaf = local_l.rsplit('/').next().unwrap_or(&local_l);
            let label = if !p4_base.is_empty() && raw_name.eq_ignore_ascii_case(&p4_base) {
                folder_leaf.to_string()
            } else {
                raw_name
            };
            sources.push((local_l.clone(), label, "LOCAL"));
        }
        if !local_r.is_empty()
            && !p4_root.eq_ignore_ascii_case(&local_r)
            && !local_l.eq_ignore_ascii_case(&local_r)
        {
            let folder_leaf = local_r.rsplit('/').next().unwrap_or(&local_r).to_string();
            sources.push((local_r, folder_leaf, "LOCAL R"));
        }
        sources
    }

    pub fn active_local_log_root(&self) -> Option<String> {
        if self.local_log_project_filter == "__ALL__" || self.local_log_all_projects {
            return None;
        }
        if !self.local_log_project_filter.is_empty() {
            return Some(self.local_log_project_filter.clone());
        }
        self.local_log_project_sources().into_iter().next().map(|(r, _, _)| r)
    }

    pub fn refresh_local_logs(&mut self) {
        self.local_logs_busy = true;
        self.local_log_page = 0;
        let q = crate::activity_db::EditLogQuery {
            project_root: self.active_local_log_root(),
            day_filter: self.local_log_day_filter.clone(),
            time_filter: self.local_log_time_filter.clone(),
            action_filter: self.local_log_action_filter.clone(),
            search: self.local_log_search.clone(),
            asc: self.local_log_asc,
            limit: 2000,
        };
        let tx = self.tx.clone();
        thread::spawn(move || {
            let (rows, days) = crate::activity_db::query_logs(&q).unwrap_or_default();
            let _ = tx.send(WorkerMsg::ActivityLogsDone(rows, days));
        });
    }

    pub fn load_local_log_diff(&mut self, row: crate::activity_db::EditLogRow) {
        self.selected_local_log_id = Some(row.id);
        if row.has_diff {
            self.p4_diff_busy = true;
            self.selected_p4_file = Some(row.rel_path.clone());
            let tx = self.tx.clone();
            let rel = row.rel_path.clone();
            let id = row.id;
            thread::spawn(move || {
                let d = crate::activity_db::read_log_diff(id).ok().flatten();
                let _ = tx.send(WorkerMsg::ActivityDiffDone(rel, d));
            });
        } else {
            self.load_p4_diff(row.rel_path);
        }
    }

    pub fn snapshot_current_changes_to_db(&mut self) {
        let active_root = self.active_local_log_root();
        let p4_root = crate::activity_db::normalize_project_root(&self.p4_config.workspace_dir);
        let active_user = if self.p4_config.user.trim().is_empty() {
            std::env::var("USERNAME").unwrap_or_else(|_| "local".to_string())
        } else {
            self.p4_config.user.trim().to_string()
        };
        let mut recorded = 0usize;

        if let Some(local_root) = active_root.filter(|r| !p4_root.eq_ignore_ascii_case(r)) {
            for e in self
                .compare_entries
                .iter()
                .filter(|e| e.status != CompareStatus::Identical)
                .take(50)
            {
                let sz = e.left_size.or(e.right_size).unwrap_or(0);
                crate::activity_db::record_edit_async(
                    local_root.clone(),
                    e.rel_path.clone(),
                    "external_edit",
                    "local_scan",
                    active_user.clone(),
                    sz,
                    format!("Local status: {:?}", e.status),
                    None,
                );
                recorded += 1;
            }
        } else {
            let ws_path = std::path::Path::new(&p4_root);
            for it in self.p4_visible_items.iter().take(50) {
                let full = std::path::Path::new(&it.full_path);
                let sz = std::fs::metadata(full).ok().map(|m| m.len()).unwrap_or(0);
                let rel = if !it.rel_path.is_empty() {
                    it.rel_path.clone()
                } else {
                    full.strip_prefix(ws_path)
                        .unwrap_or(full)
                        .to_string_lossy()
                        .replace('\\', "/")
                };
                crate::activity_db::record_edit_async(
                    p4_root.clone(),
                    rel,
                    "external_edit",
                    "scan_snapshot",
                    active_user.clone(),
                    sz,
                    format!("P4 status: {}", it.tag),
                    None,
                );
                recorded += 1;
            }
        }
        self.status_banner = format!("Snapshotted {recorded} file(s) to SQLite Dev Log");
        self.refresh_local_logs();
    }

    pub fn load_p4_cl(&mut self, cl: String) {
        self.selected_p4_cl = Some(cl.clone());
        self.p4_cl_detail = "Loading changelist...".into();
        self.p4_cl_files.clear();
        self.p4_file_diff = None;
        self.p4_diff_error = None;
        let cfg = self.p4_config.clone();
        let tx = self.tx.clone();
        thread::spawn(move || {
            let detail = vcs_p4::read_changelist_detail(&cfg, &cl);
            let files = vcs_p4::parse_describe_files(&detail);
            let _ = tx.send(WorkerMsg::P4ClDone(cl, detail, files));
        });
    }


}
