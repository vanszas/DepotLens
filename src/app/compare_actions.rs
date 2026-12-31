use super::*;

impl VersioningApp {
    pub fn try_load_cached_compare(&mut self) -> bool {
        let left = self.left_path.clone();
        let right = self.right_path.clone();
        if left.trim().is_empty() || right.trim().is_empty() {
            return false;
        }
        let ignore_noise = self.ignore_noise;
        let verify_hash = self.verify_hash;
        let ignore_eol = self.ignore_eol;
        let game_only = self.game_only;
        let include_identical = self.compare_filter == CompareFilter::All;
        self.detected_game_dirs = compare::detect_shared_ue_game_dirs(
            std::path::Path::new(left.trim()),
            std::path::Path::new(right.trim()),
        );
        let key = scan_cache_key(&left, &right, ignore_noise, verify_hash, ignore_eol, game_only, include_identical);
        let Some(cached) = load_scan_cache(&key) else {
            return false;
        };
        let changed = cached.stats.modified
            + cached.stats.only_left
            + cached.stats.only_right
            + cached.stats.binary_diff;
        self.compare_busy = false;
        self.compare_started = None;
        self.compare_error = None;
        self.compare_entries = cached.entries;
        self.compare_stats = Some(cached.stats);
        self.last_cache_key = Some(key);
        self.tree_dirty = true;
        self.status_banner = format!("Cached • {} changed (click Refresh to rescan)", changed);
        self.rebuild_flat_tree_if_needed();
        true
    }

    pub fn start_compare_force(&mut self) {
        if !self.compare_entries.is_empty()
            && !self.left_path.trim().is_empty()
            && !self.right_path.trim().is_empty()
        {
            self.status_banner = "Refreshing changes (cache active)...".into();
            self.start_compare_silent();
            return;
        }
        self.last_cache_key = None;
        self.start_compare_inner(true);
    }

    pub fn start_compare(&mut self) {
        self.start_compare_inner(false);
    }

    fn start_compare_inner(&mut self, force: bool) {
        // Cancel any previous running scan
        self.compare_progress.cancel.store(true, Ordering::Relaxed);
        self.compare_job_id += 1;
        let job_id = self.compare_job_id;

        let progress = Arc::new(CompareProgress::default());
        progress.reset();
        self.compare_progress = Arc::clone(&progress);

        self.save_config();
        self.compare_busy = true;
        self.compare_started = Some(Instant::now());
        self.compare_error = None;
        self.compare_stats = None;
        self.compare_entries.clear();
        self.flat_tree_rows.clear();
        self.flat_file_rows.clear();
        self.scope_pills.clear();
        self.active_scope.clear();
        self.active_sub_scope.clear();
        self.sub_scope_pills.clear();
        self.reviewed_files.clear();
        self.hide_reviewed = false;
        self.collapsed_folders.clear();
        self.auto_collapsed_large_scan = false;
        self.tree_dirty = false;
        self.include_identical_in_scan = self.compare_filter == CompareFilter::All;
        self.selected_compare_file = None;
        self.scroll_to_selected = false;
        self.selected_file_diff = None;
        self.status_banner = "Streaming compare...".into();

        let left = self.left_path.clone();
        let right = self.right_path.clone();
        let ignore_noise = self.ignore_noise;
        let game_only = self.game_only;
        let verify_hash = self.verify_hash;
        let ignore_eol = self.ignore_eol;
        let include_identical = self.include_identical_in_scan;
        self.detected_game_dirs = compare::detect_shared_ue_game_dirs(std::path::Path::new(left.trim()), std::path::Path::new(right.trim()));
        let key = scan_cache_key(&left, &right, ignore_noise, verify_hash, ignore_eol, game_only, include_identical);

        // Instant load from persistent scan cache when available (click Play again to force fresh rescan).
        if !force && self.last_cache_key.as_deref() != Some(key.as_str()) {
            if let Some(cached) = load_scan_cache(&key) {
                let changed = cached.stats.modified
                    + cached.stats.only_left
                    + cached.stats.only_right
                    + cached.stats.binary_diff;
                self.compare_busy = false;
                self.compare_started = None;
                self.compare_error = None;
                self.compare_entries = cached.entries;
                self.compare_stats = Some(cached.stats);
                self.last_cache_key = Some(key);
                self.tree_dirty = true;
                self.status_banner = format!(
                    "Cached: {} changed (click Play to rescan)",
                    changed
                );
                self.rebuild_flat_tree_if_needed();
                return;
            }
        }
        self.last_cache_key = Some(key);
        let tx = self.tx.clone();

        thread::spawn(move || {
            let res = compare::compare_projects_streaming(
                &left,
                &right,
                ignore_noise,
                verify_hash,
                ignore_eol,
                include_identical,
                game_only,
                &progress,
                |batch| {
                    let _ = tx.send(WorkerMsg::CompareBatch(job_id, batch));
                },
            );
            let _ = tx.send(WorkerMsg::CompareDone(job_id, res));
        });
    }

    pub fn cancel_compare(&mut self) {
        self.compare_progress.cancel.store(true, Ordering::Relaxed);
        self.status_banner = "Cancelling scan...".into();
    }


    pub fn rebuild_flat_tree_if_needed(&mut self) {
        if !self.tree_dirty {
            return;
        }
        // Adaptive throttle while streaming so even massive scans keep 60 FPS UI
        if self.compare_busy {
            let min_ms = match self.compare_entries.len() {
                0..=2_000 => 120,
                2_001..=15_000 => 350,
                _ => 800,
            };
            if self.last_tree_rebuild.elapsed().as_millis() < min_ms {
                return;
            }
        }
        self.tree_dirty = false;
        self.last_tree_rebuild = Instant::now();

        if !self.flat_view && !self.auto_collapsed_large_scan && self.compare_entries.len() > 500 {
            self.auto_collapsed_large_scan = true;
            for entry in &self.compare_entries {
                if let Some((top, _)) = entry.rel_path.split_once('/') {
                    self.collapsed_folders.insert(top.to_string());
                }
            }
        }

        let query = self.compare_search.trim().to_ascii_lowercase();
        let filter = self.compare_filter;
        let code_only = self.code_only;
        let active_scope = self.active_scope.clone();
        let scope_prefix = if active_scope.is_empty() || active_scope == "(root)" {
            String::new()
        } else {
            format!("{active_scope}/")
        };

        let mut scope_counts: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
        let mut sub_counts: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
        let active_sub = self.active_sub_scope.clone();
        let sub_prefix = if !active_scope.is_empty() && active_scope != "(root)" && !active_sub.is_empty() { format!("{active_scope}/{active_sub}/") } else { String::new() };
        let mut flat_rows: Vec<CompareEntry> = Vec::new();
        let mut root = if self.flat_view {
            None
        } else {
            Some(TempFolder::default())
        };

        let mut t_mod_bin = 0usize;
        let mut t_right = 0usize;
        let mut t_left = 0usize;
        let mut t_total = 0usize;
        for entry in &self.compare_entries {
            let in_target = match self.compare_target {
                ScopeTarget::All => true,
                ScopeTarget::Engine => {
                    entry.rel_path.starts_with("Engine/") || entry.rel_path.starts_with("engine/")
                }
                ScopeTarget::Project => {
                    if !self.detected_game_dirs.is_empty() {
                        let t = entry.rel_path.split_once('/').map(|(x, _)| x).unwrap_or("");
                        self.detected_game_dirs.iter().any(|g| g.eq_ignore_ascii_case(t))
                    } else {
                        !entry.rel_path.starts_with("Engine/") && !entry.rel_path.starts_with("engine/")
                    }
                }
            };
            if in_target {
                t_total += 1;
                match entry.status {
                    CompareStatus::Modified | CompareStatus::BinaryDiff => t_mod_bin += 1,
                    CompareStatus::OnlyRight => t_right += 1,
                    CompareStatus::OnlyLeft => t_left += 1,
                    CompareStatus::Identical => {}
                }
            }
            let ok_filter = match filter {
                CompareFilter::Changed => entry.status.is_changed(),
                CompareFilter::Modified => {
                    matches!(entry.status, CompareStatus::Modified | CompareStatus::BinaryDiff)
                }
                CompareFilter::OnlyLeft => entry.status == CompareStatus::OnlyLeft,
                CompareFilter::OnlyRight => entry.status == CompareStatus::OnlyRight,
                CompareFilter::Binary => entry.status == CompareStatus::BinaryDiff,
                CompareFilter::All => true,
            };
            if !ok_filter {
                continue;
            }
            if code_only && !compare::is_code_ext(&entry.rel_path) {
                continue;
            }
            if self.hide_reviewed && self.reviewed_files.contains(&entry.rel_path) {
                continue;
            }
            match self.compare_target {
                ScopeTarget::All => {}
                ScopeTarget::Engine => {
                    if !entry.rel_path.starts_with("Engine/") && !entry.rel_path.starts_with("engine/") {
                        continue;
                    }
                }
                ScopeTarget::Project => {
                    if !self.detected_game_dirs.is_empty() {
                        let t = entry.rel_path.split_once('/').map(|(x, _)| x).unwrap_or("");
                        if !self.detected_game_dirs.iter().any(|g| g.eq_ignore_ascii_case(t)) {
                            continue;
                        }
                    } else if entry.rel_path.starts_with("Engine/") || entry.rel_path.starts_with("engine/") {
                        continue;
                    }
                }
            }

            let top = entry
                .rel_path
                .split_once('/')
                .map(|(t, _)| t)
                .unwrap_or("(root)");
            *scope_counts.entry(top.to_string()).or_insert(0) += 1;

            if !active_scope.is_empty() {
                if active_scope == "(root)" {
                    if entry.rel_path.contains('/') {
                        continue;
                    }
                } else if !entry.rel_path.starts_with(&scope_prefix) && top != active_scope {
                    continue;
                } else if let Some(rest) = entry.rel_path.strip_prefix(&scope_prefix) {
                    if let Some((sub, _)) = rest.split_once('/') {
                        *sub_counts.entry(sub.to_string()).or_insert(0) += 1;
                    }
                }
                if !sub_prefix.is_empty() && !entry.rel_path.starts_with(&sub_prefix) {
                    continue;
                }
            }

            if !query.is_empty() && !entry.rel_path.to_ascii_lowercase().contains(&query) {
                continue;
            }

            if self.flat_view {
                flat_rows.push(entry.clone());
            } else if let Some(ref mut r) = root {
                let parts: Vec<&str> = entry.rel_path.split('/').filter(|s| !s.is_empty()).collect();
                if !parts.is_empty() {
                    r.insert(&parts, entry);
                }
            }
        }

        self.target_counts = (t_mod_bin, t_right, t_left, t_total);
        let mut pills: Vec<(String, usize)> = scope_counts.into_iter().collect();
        pills.sort_by(|(a_name, a_cnt), (b_name, b_cnt)| {
            let rank = |s: &str| {
                if self.detected_game_dirs.iter().any(|g| s.eq_ignore_ascii_case(g)) {
                    0u8
                } else if s.eq_ignore_ascii_case("Engine") {
                    2u8
                } else if s == "(root)" {
                    3u8
                } else {
                    1u8
                }
            };
            rank(a_name)
                .cmp(&rank(b_name))
                .then_with(|| b_cnt.cmp(a_cnt))
                .then_with(|| a_name.to_ascii_lowercase().cmp(&b_name.to_ascii_lowercase()))
        });
        self.scope_pills = pills;
        let mut subs: Vec<(String, usize)> = sub_counts.into_iter().collect();
        subs.sort_by(|(an, ac), (bn, bc)| {
            let srank = |s: &str| match s.to_ascii_lowercase().as_str() {
                "source" => 0u8,
                "config" => 1u8,
                "plugins" => 2u8,
                "content" => 3u8,
                _ => 4u8,
            };
            srank(an).cmp(&srank(bn)).then_with(|| bc.cmp(ac))
        });
        self.sub_scope_pills = subs;

        if self.flat_view {
            if self.sort_by_size {
                flat_rows.sort_by(|x, y| {
                    let sx = x.right_size.or(x.left_size).unwrap_or(0);
                    let sy = y.right_size.or(y.left_size).unwrap_or(0);
                    sy.cmp(&sx).then_with(|| {
                        x.rel_path
                            .to_ascii_lowercase()
                            .cmp(&y.rel_path.to_ascii_lowercase())
                    })
                });
            } else {
                flat_rows.sort_by(|x, y| {
                    let rank = |p: &str| {
                        let top = p.split_once('/').map(|(t, _)| t).unwrap_or(""); if self.detected_game_dirs.iter().any(|g| top.eq_ignore_ascii_case(g)) {
                            0u8
                        } else if p.starts_with("Engine/") || p.starts_with("engine/") {
                            2u8
                        } else {
                            1u8
                        }
                    };
                    rank(&x.rel_path)
                        .cmp(&rank(&y.rel_path))
                        .then_with(|| {
                            x.rel_path
                                .to_ascii_lowercase()
                                .cmp(&y.rel_path.to_ascii_lowercase())
                        })
                });
            }
            self.flat_file_rows = flat_rows;
            self.flat_tree_rows.clear();
            if self.selected_compare_file.is_none() && !self.flat_file_rows.is_empty() {
                let first = self.flat_file_rows[0].rel_path.clone();
                self.load_compare_diff(first);
            }
        } else {
            let mut out = Vec::new();
            if let Some(r) = root {
                r.flatten(0, "", &self.collapsed_folders, &mut out);
            }
            self.flat_tree_rows = out;
        }
    }

    pub fn review_and_next_compare(&mut self) {
        if let Some(cur) = self.selected_compare_file.clone() {
            self.reviewed_files.insert(cur);
        }
        self.select_adjacent_file(1);
    }

    pub fn select_adjacent_file(&mut self, delta: isize) {
        if self.flat_file_rows.is_empty() {
            return;
        }
        let len = self.flat_file_rows.len() as isize;
        let next_idx = if let Some(ref cur) = self.selected_compare_file {
            if let Some(pos) = self.flat_file_rows.iter().position(|e| &e.rel_path == cur) {
                (pos as isize + delta).clamp(0, len - 1) as usize
            } else {
                0
            }
        } else {
            0
        };
        let path = self.flat_file_rows[next_idx].rel_path.clone();
        self.scroll_to_selected = true;
        self.load_compare_diff(path);
    }
    pub fn collapse_all_folders(&mut self) {
        for row in &self.flat_tree_rows {
            if row.is_folder {
                self.collapsed_folders.insert(row.full_path.clone());
            }
        }
        // Also collect all ancestor folders from compare_entries so nothing stays expanded
        for e in &self.compare_entries {
            let mut acc = String::new();
            let mut parts = e.rel_path.split('/').peekable();
            while let Some(seg) = parts.next() {
                if parts.peek().is_none() {
                    break;
                }
                if !acc.is_empty() {
                    acc.push('/');
                }
                acc.push_str(seg);
                self.collapsed_folders.insert(acc.clone());
            }
        }
        self.tree_dirty = true;
    }

    pub fn expand_all_folders(&mut self) {
        self.collapsed_folders.clear();
        self.tree_dirty = true;
    }

    pub fn load_compare_diff(&mut self, rel_path: String) {
        self.diff_job_id += 1;
        let job_id = self.diff_job_id;
        self.selected_compare_file = Some(rel_path.clone());
        self.current_hunk_idx = 0;
        self.pending_diff_scroll_y = Some(0.0);
        self.compare_edit_mode = false;
        self.inline_edit_dirty = false;
        self.inline_edit_path = None;
        self.diff_busy = true;
        self.status_banner = format!("Diffing {rel_path}...");

        let left = self.left_path.clone();
        let right = self.right_path.clone();
        let tx = self.tx.clone();
        thread::spawn(move || {
            let res = compare::diff_files(&left, &right, &rel_path, 3);
            let _ = tx.send(WorkerMsg::DiffDone(job_id, res));
        });
    }

    pub fn refresh_p4_health(&mut self) {
        if self.p4_health_busy || self.p4_config.workspace_dir.trim().is_empty() {
            return;
        }
        self.p4_health_busy = true;
        self.p4_folder_drill_cache.clear();
        self.storage_scan_done.store(0, Ordering::Relaxed);
        self.storage_scan_total.store(0, Ordering::Relaxed);
        self.storage_scan_started = Some(Instant::now());
        let done = Arc::clone(&self.storage_scan_done);
        let total = Arc::clone(&self.storage_scan_total);
        let cfg = self.p4_config.clone();
        let ws = std::path::PathBuf::from(cfg.workspace_dir.trim());
        let tx = self.tx.clone();
        thread::spawn(move || {
            let ig = vcs_p4::check_p4ignore_status(&cfg);
            let st = vcs_p4::scan_directory_breakdown_progress(&ws, &ws, &done, &total);
            let _ = tx.send(WorkerMsg::P4HealthDone(ig, st));
        });
    }

    pub fn sync_compare_filter_to_folder(&mut self, rel_folder: Option<&str>) {
        self.compare_target = ScopeTarget::All;
        self.game_only = false;
        if let Some(rel) = rel_folder {
            let norm = rel.trim().trim_matches('/').replace('\\', "/");
            if norm.is_empty() {
                self.active_scope.clear();
                self.active_sub_scope.clear();
                self.compare_search.clear();
            } else {
                let parts: Vec<&str> = norm.split('/').filter(|p| !p.is_empty()).collect();
                self.active_scope = parts.first().map(|s| (*s).to_string()).unwrap_or_default();
                self.active_sub_scope = parts.get(1).map(|s| (*s).to_string()).unwrap_or_default();
                if parts.len() >= 3 {
                    self.compare_search = format!("{norm}/");
                } else {
                    self.compare_search.clear();
                }
            }
        } else {
            self.active_scope.clear();
            self.active_sub_scope.clear();
            self.compare_search.clear();
        }
        self.tree_dirty = true;
    }

    pub fn refresh_compare_storage(&mut self) {
        let left_s = self.left_path.trim().to_string();
        let right_s = self.right_path.trim().to_string();
        if left_s.is_empty() && right_s.is_empty() {
            return;
        }
        let left = PathBuf::from(&left_s);
        let right = PathBuf::from(&right_s);
        self.storage_scan_done.store(0, Ordering::Relaxed);
        self.storage_scan_total.store(0, Ordering::Relaxed);
        self.storage_scan_started = Some(Instant::now());
        let done = Arc::clone(&self.storage_scan_done);
        let total = Arc::clone(&self.storage_scan_total);
        if let Some(dir) = self.compare_folder_drill_path.clone() {
            let rel = dir
                .strip_prefix(&right)
                .or_else(|_| dir.strip_prefix(&left))
                .map(|r| r.to_string_lossy().replace('\\', "/"))
                .unwrap_or_default();
            self.compare_folder_drill_cache.remove(&dir);
            self.compare_folder_drill_busy = true;
            let tx = self.tx.clone();
            thread::spawn(move || {
                let st = vcs_p4::scan_compare_directory_breakdown_progress(&rel, &left, &right, &done, &total);
                let _ = tx.send(WorkerMsg::CompareStorageDone(Some(dir), st));
            });
        } else {
            self.compare_storage_busy = true;
            self.compare_folder_drill_cache.clear();
            let tx = self.tx.clone();
            thread::spawn(move || {
                let st = vcs_p4::scan_compare_directory_breakdown_progress("", &left, &right, &done, &total);
                let _ = tx.send(WorkerMsg::CompareStorageDone(None, st));
            });
        }
    }

    pub fn open_compare_folder_drill(&mut self, dir: PathBuf) {
        let left = PathBuf::from(self.left_path.trim());
        let right = PathBuf::from(self.right_path.trim());
        let dir_s = dir.to_string_lossy().trim_end_matches(&['\\', '/'][..]).to_string();
        let same_root = dir_s.eq_ignore_ascii_case(right.to_string_lossy().trim_end_matches(&['\\', '/'][..]))
            || dir_s.eq_ignore_ascii_case(left.to_string_lossy().trim_end_matches(&['\\', '/'][..]));
        if same_root {
            self.compare_folder_drill_path = None;
            self.compare_storage_filter = 0;
            self.sync_compare_filter_to_folder(None);
            return;
        }
        let rel = dir
            .strip_prefix(&right)
            .or_else(|_| dir.strip_prefix(&left))
            .map(|r| r.to_string_lossy().replace('\\', "/"))
            .unwrap_or_else(|_| dir.to_string_lossy().replace('\\', "/"));
        self.sync_compare_filter_to_folder(Some(&rel));
        self.compare_folder_drill_path = Some(dir.clone());
        self.compare_storage_filter = 0;
        if self.compare_folder_drill_cache.contains_key(&dir) {
            return;
        }
        self.storage_scan_done.store(0, Ordering::Relaxed);
        self.storage_scan_total.store(0, Ordering::Relaxed);
        self.storage_scan_started = Some(Instant::now());
        let done = Arc::clone(&self.storage_scan_done);
        let total = Arc::clone(&self.storage_scan_total);
        self.compare_folder_drill_busy = true;
        let tx = self.tx.clone();
        thread::spawn(move || {
            let st = vcs_p4::scan_compare_directory_breakdown_progress(&rel, &left, &right, &done, &total);
            let _ = tx.send(WorkerMsg::CompareStorageDone(Some(dir), st));
        });
    }


    pub fn start_compare_silent(&mut self) {
        if self.compare_busy
            || self.compare_silent_busy
            || self.left_path.trim().is_empty()
            || self.right_path.trim().is_empty()
        {
            return;
        }
        let left = self.left_path.clone();
        let right = self.right_path.clone();
        let ignore_noise = self.ignore_noise;
        let verify_hash = self.verify_hash;
        let ignore_eol = self.ignore_eol;
        let game_only = self.game_only;
        let scoped_project =
            self.compare_target == ScopeTarget::Project && !self.detected_game_dirs.is_empty();
        let effective_game_only = game_only || scoped_project;
        let include_identical = self.compare_filter == CompareFilter::All;
        let key = scan_cache_key(
            &left,
            &right,
            ignore_noise,
            verify_hash,
            ignore_eol,
            game_only,
            include_identical,
        );
        self.compare_silent_busy = true;
        self.compare_started = Some(Instant::now());
        self.last_compare_sync = Instant::now();
        let progress = Arc::new(CompareProgress::default());
        progress.reset();
        self.compare_progress = Arc::clone(&progress);
        let tx = self.tx.clone();
        thread::spawn(move || {
            let collected = std::sync::Mutex::new(Vec::new());
            let stats_res = compare::compare_projects_streaming(
                &left,
                &right,
                ignore_noise,
                verify_hash,
                ignore_eol,
                include_identical,
                effective_game_only,
                &progress,
                |batch| {
                    if let Ok(mut g) = collected.lock() {
                        for entry in batch {
                            let is_mod = matches!(
                                entry.status,
                                CompareStatus::Modified | CompareStatus::BinaryDiff
                            );
                            let is_non_engine = !entry.rel_path.starts_with("Engine/")
                                && !entry.rel_path.starts_with("engine/");
                            if is_non_engine || is_mod {
                                if g.len() < 250_000 {
                                    g.push(entry);
                                }
                            } else if g.len() < MAX_GUI_ENTRIES {
                                g.push(entry);
                            }
                        }
                    }
                },
            );
            if let Ok(stats) = stats_res {
                if !stats.cancelled {
                    let entries = collected.into_inner().unwrap_or_default();
                    let _ = tx.send(WorkerMsg::CompareSilentDone(
                        key,
                        entries,
                        stats,
                        scoped_project,
                    ));
                }
            }
        });
    }


}
