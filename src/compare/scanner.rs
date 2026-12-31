use super::*;

pub(super) fn partial_xxh3(path: &Path, size: u64) -> Option<u64> {
    let mut f = File::open(path).ok()?;
    let mut buf = vec![0u8; (PARTIAL_SAMPLE_BYTES as usize).min(size.max(1) as usize)];

    if size <= PARTIAL_SAMPLE_BYTES * 2 {
        let mut hasher = Xxh3::new();
        loop {
            let n = f.read(&mut buf).ok()?;
            if n == 0 {
                break;
            }
            hasher.update(&buf[..n]);
        }
        return Some(hasher.digest());
    }

    let n_head = f.read(&mut buf).ok()?;
    let mut hasher = Xxh3::new();
    hasher.update(&buf[..n_head]);
    f.seek(SeekFrom::End(-(PARTIAL_SAMPLE_BYTES as i64))).ok()?;
    let n_tail = f.read(&mut buf).ok()?;
    hasher.update(&buf[..n_tail]);
    Some(hasher.digest())
}

pub(super) fn full_xxh3(path: &Path) -> Option<u64> {
    let mut f = File::open(path).ok()?;
    let mut hasher = Xxh3::new();
    let mut buf = [0u8; 65536];
    loop {
        let n = f.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Some(hasher.digest())
}

/// Compute XXH3 hash ignoring `\r` (CR) bytes so Windows CRLF and Unix LF match identically.
/// Zero String allocation, zero UTF-8 decoding.
/// Zero-allocation simultaneous CRLF-insensitive byte comparator.
/// Short-circuits on the very first differing byte instead of hashing both full files.
pub(super) fn streams_equal_ignore_cr(left: &Path, right: &Path) -> bool {
    let (Ok(mut fa), Ok(mut fb)) = (File::open(left), File::open(right)) else {
        return false;
    };
    let mut ba = [0u8; 8192];
    let mut bb = [0u8; 8192];
    let (mut ia, mut na) = (0usize, 0usize);
    let (mut ib, mut nb) = (0usize, 0usize);

    loop {
        while ia < na && ba[ia] == b'\r' {
            ia += 1;
        }
        if ia >= na {
            match fa.read(&mut ba) {
                Ok(0) => { na = 0; ia = 0; }
                Ok(n) => { na = n; ia = 0; continue; }
                Err(_) => return false,
            }
        }
        while ib < nb && bb[ib] == b'\r' {
            ib += 1;
        }
        if ib >= nb {
            match fb.read(&mut bb) {
                Ok(0) => { nb = 0; ib = 0; }
                Ok(n) => { nb = n; ib = 0; continue; }
                Err(_) => return false,
            }
        }
        if ia >= na && ib >= nb {
            return true;
        }
        if ia >= na || ib >= nb || ba[ia] != bb[ib] {
            return false;
        }
        ia += 1;
        ib += 1;
    }
}

pub(super) fn files_identical_content(left: &Path, right: &Path, left_size: u64, right_size: u64, ignore_eol: bool, is_bin: bool) -> bool {
    if left_size == 0 && right_size == 0 {
        return true;
    }
    if ignore_eol && !is_bin {
        // O(1) zero-I/O mathematical reject: CRLF-only delta can never more than double file size.
        if left_size == 0 || right_size == 0 {
            return false;
        }
        if left_size.max(right_size) > left_size.min(right_size).saturating_mul(2) {
            return false;
        }
        return streams_equal_ignore_cr(left, right);
    }
    if left_size != right_size {
        return false;
    }
    if left_size <= PARTIAL_SAMPLE_BYTES * 2 {
        let (lb, rb) = (fs::read(left).ok(), fs::read(right).ok());
        return match (lb, rb) {
            (Some(a), Some(b)) => xxh3_64(&a) == xxh3_64(&b),
            _ => false,
        };
    }
    if partial_xxh3(left, left_size) != partial_xxh3(right, left_size) {
        return false;
    }
    full_xxh3(left) == full_xxh3(right)
}

pub(super) struct HashCandidate {
    left_path: PathBuf,
    right_path: PathBuf,
    rel_path: String,
    left_size: u64,
    right_size: u64,
}

#[derive(Clone, Copy)]
pub(super) struct ScanCtx<'a> {
    ignores: &'a [&'a str],
    ignore_rules: &'a crate::p4ignore::IgnoreRules,
    verify_hash: bool,
    ignore_eol: bool,
    include_identical: bool,
    progress: &'a CompareProgress,
    candidates: &'a Mutex<Vec<HashCandidate>>,
    on_batch: &'a (dyn Fn(Vec<CompareEntry>) + Sync),
}

pub(super) fn record_and_push(
    ctx: &ScanCtx<'_>,
    batch: &mut Vec<CompareEntry>,
    entry: CompareEntry,
) {
    match entry.status {
        CompareStatus::Identical => {
            ctx.progress.identical.fetch_add(1, Ordering::Relaxed);
            if ctx.include_identical {
                batch.push(entry);
            }
        }
        CompareStatus::Modified => {
            ctx.progress.modified.fetch_add(1, Ordering::Relaxed);
            batch.push(entry);
        }
        CompareStatus::OnlyLeft => {
            ctx.progress.only_left.fetch_add(1, Ordering::Relaxed);
            batch.push(entry);
        }
        CompareStatus::OnlyRight => {
            ctx.progress.only_right.fetch_add(1, Ordering::Relaxed);
            batch.push(entry);
        }
        CompareStatus::BinaryDiff => {
            ctx.progress.binary_diff.fetch_add(1, Ordering::Relaxed);
            batch.push(entry);
        }
    }

    if batch.len() >= STREAM_FLUSH_THRESHOLD {
        let send = std::mem::take(batch);
        (ctx.on_batch)(send);
    }
}

pub(super) fn join_rel(prefix: &str, name: &str) -> String {
    if prefix.is_empty() {
        name.to_string()
    } else {
        let mut s = String::with_capacity(prefix.len() + 1 + name.len());
        s.push_str(prefix);
        s.push('/');
        s.push_str(name);
        s
    }
}

/// Walk a directory that only exists on one side (Project A or Project B).
pub(super) fn walk_single_side(dir: &Path, rel_prefix: &str, only_left: bool, ctx: &ScanCtx<'_>) {
    if ctx.progress.cancel.load(Ordering::Relaxed) {
        return;
    }
    ctx.progress.dirs_scanned.fetch_add(1, Ordering::Relaxed);
    let children = win_walk::read_dir_sorted(dir, ctx.ignores);
    let mut batch = Vec::new();
    let mut subdirs: Vec<(PathBuf, String)> = Vec::new();

    for c in children {
        let rel = join_rel(rel_prefix, &c.name);
        if ctx.ignore_rules.is_ignored(&rel, c.is_dir) {
            continue;
        }
        if c.is_dir {
            subdirs.push((dir.join(&c.name), rel));
        } else {
            ctx.progress.files_scanned.fetch_add(1, Ordering::Relaxed);
            let entry = if only_left {
                CompareEntry {
                    rel_path: rel,
                    status: CompareStatus::OnlyLeft,
                    left_size: Some(c.meta.size),
                    right_size: None,
                }
            } else {
                CompareEntry {
                    rel_path: rel,
                    status: CompareStatus::OnlyRight,
                    left_size: None,
                    right_size: Some(c.meta.size),
                }
            };
            record_and_push(ctx, &mut batch, entry);
        }
    }

    if !batch.is_empty() {
        (ctx.on_batch)(batch);
    }

    if !subdirs.is_empty() && !ctx.progress.cancel.load(Ordering::Relaxed) {
        subdirs.par_iter().for_each(|(p, r)| {
            walk_single_side(p, r, only_left, ctx);
        });
    }
}

// Unused single-file helper removed after two-pass XXH3 upgrade.

pub(super) enum SubTask {
    Pair(PathBuf, PathBuf, String),
    OnlyLeft(PathBuf, String),
    OnlyRight(PathBuf, String),
}

/// Lockstep parallel directory comparison:
/// Reads folder A and folder B simultaneously, merges sorted entries in O(N),
/// streams changed entries immediately as they are found without buffering 100k+ files first!
pub(super) fn walk_pair_parallel(left_dir: &Path, right_dir: &Path, rel_prefix: &str, ctx: &ScanCtx<'_>) {
    if ctx.progress.cancel.load(Ordering::Relaxed) {
        return;
    }
    ctx.progress.dirs_scanned.fetch_add(1, Ordering::Relaxed);

    let (mut left_children, mut right_children) = rayon::join(
        || win_walk::read_dir_sorted(left_dir, ctx.ignores),
        || win_walk::read_dir_sorted(right_dir, ctx.ignores),
    );
    left_children.retain(|c| !ctx.ignore_rules.is_ignored(&join_rel(rel_prefix, &c.name), c.is_dir));
    right_children.retain(|c| !ctx.ignore_rules.is_ignored(&join_rel(rel_prefix, &c.name), c.is_dir));

    let mut i = 0usize;
    let mut j = 0usize;
    let mut batch = Vec::new();
    let mut tasks: Vec<SubTask> = Vec::new();
    let mut hash_pairs: Vec<(String, String, FileMeta, FileMeta)> = Vec::new();

    while i < left_children.len() && j < right_children.len() {
        let l = &left_children[i];
        let r = &right_children[j];

        match l.name_lower.cmp(&r.name_lower) {
            CmpOrdering::Less => {
                let rel = join_rel(rel_prefix, &l.name);
                if l.is_dir {
                    tasks.push(SubTask::OnlyLeft(left_dir.join(&l.name), rel));
                } else {
                    ctx.progress.files_scanned.fetch_add(1, Ordering::Relaxed);
                    record_and_push(
                        ctx,
                        &mut batch,
                        CompareEntry {
                            rel_path: rel,
                            status: CompareStatus::OnlyLeft,
                            left_size: Some(l.meta.size),
                            right_size: None,
                        },
                    );
                }
                i += 1;
            }
            CmpOrdering::Greater => {
                let rel = join_rel(rel_prefix, &r.name);
                if r.is_dir {
                    tasks.push(SubTask::OnlyRight(right_dir.join(&r.name), rel));
                } else {
                    ctx.progress.files_scanned.fetch_add(1, Ordering::Relaxed);
                    record_and_push(
                        ctx,
                        &mut batch,
                        CompareEntry {
                            rel_path: rel,
                            status: CompareStatus::OnlyRight,
                            left_size: None,
                            right_size: Some(r.meta.size),
                        },
                    );
                }
                j += 1;
            }
            CmpOrdering::Equal => {
                let rel = join_rel(rel_prefix, &l.name);
                match (l.is_dir, r.is_dir) {
                    (true, true) => {
                        tasks.push(SubTask::Pair(
                            left_dir.join(&l.name),
                            right_dir.join(&r.name),
                            rel,
                        ));
                    }
                    (false, false) => {
                        ctx.progress.files_scanned.fetch_add(1, Ordering::Relaxed);
                        let is_bin = is_binary_ext(&rel);
                        if l.meta.size != r.meta.size {
                            if is_bin || !ctx.ignore_eol {
                                let status = if is_bin {
                                    CompareStatus::BinaryDiff
                                } else {
                                    CompareStatus::Modified
                                };
                                record_and_push(
                                    ctx,
                                    &mut batch,
                                    CompareEntry {
                                        rel_path: rel,
                                        status,
                                        left_size: Some(l.meta.size),
                                        right_size: Some(r.meta.size),
                                    },
                                );
                            } else if l.meta.size.max(r.meta.size) <= 32_768 {
                                // Small text file: verify immediately so real Modified (M) files stream in Pass 1
                                // and can be opened/inspected while the rest of the scan continues.
                                let lp = left_dir.join(&l.name);
                                let rp = right_dir.join(&r.name);
                                let status = if files_identical_content(&lp, &rp, l.meta.size, r.meta.size, ctx.ignore_eol, false) {
                                    CompareStatus::Identical
                                } else {
                                    CompareStatus::Modified
                                };
                                record_and_push(
                                    ctx,
                                    &mut batch,
                                    CompareEntry {
                                        rel_path: rel,
                                        status,
                                        left_size: Some(l.meta.size),
                                        right_size: Some(r.meta.size),
                                    },
                                );
                            } else {
                                // Larger text file: verify in Pass 2 with byte-level progress.
                                hash_pairs.push((l.name.clone(), rel, l.meta, r.meta));
                            }
                        } else if !ctx.verify_hash && l.meta.last_write_ft == r.meta.last_write_ft {
                            record_and_push(
                                ctx,
                                &mut batch,
                                CompareEntry {
                                    rel_path: rel,
                                    status: CompareStatus::Identical,
                                    left_size: Some(l.meta.size),
                                    right_size: Some(r.meta.size),
                                },
                            );
                        } else {
                            hash_pairs.push((l.name.clone(), rel, l.meta, r.meta));
                        }
                    }
                    (true, false) => {
                        tasks.push(SubTask::OnlyLeft(left_dir.join(&l.name), rel.clone()));
                        ctx.progress.files_scanned.fetch_add(1, Ordering::Relaxed);
                        record_and_push(
                            ctx,
                            &mut batch,
                            CompareEntry {
                                rel_path: rel,
                                status: CompareStatus::OnlyRight,
                                left_size: None,
                                right_size: Some(r.meta.size),
                            },
                        );
                    }
                    (false, true) => {
                        ctx.progress.files_scanned.fetch_add(1, Ordering::Relaxed);
                        record_and_push(
                            ctx,
                            &mut batch,
                            CompareEntry {
                                rel_path: rel.clone(),
                                status: CompareStatus::OnlyLeft,
                                left_size: Some(l.meta.size),
                                right_size: None,
                            },
                        );
                        tasks.push(SubTask::OnlyRight(right_dir.join(&r.name), rel));
                    }
                }
                i += 1;
                j += 1;
            }
        }
    }

    while i < left_children.len() {
        let l = &left_children[i];
        let rel = join_rel(rel_prefix, &l.name);
        if l.is_dir {
            tasks.push(SubTask::OnlyLeft(left_dir.join(&l.name), rel));
        } else {
            ctx.progress.files_scanned.fetch_add(1, Ordering::Relaxed);
            record_and_push(
                ctx,
                &mut batch,
                CompareEntry {
                    rel_path: rel,
                    status: CompareStatus::OnlyLeft,
                    left_size: Some(l.meta.size),
                    right_size: None,
                },
            );
        }
        i += 1;
    }

    while j < right_children.len() {
        let r = &right_children[j];
        let rel = join_rel(rel_prefix, &r.name);
        if r.is_dir {
            tasks.push(SubTask::OnlyRight(right_dir.join(&r.name), rel));
        } else {
            ctx.progress.files_scanned.fetch_add(1, Ordering::Relaxed);
            record_and_push(
                ctx,
                &mut batch,
                CompareEntry {
                    rel_path: rel,
                    status: CompareStatus::OnlyRight,
                    left_size: None,
                    right_size: Some(r.meta.size),
                },
            );
        }
        j += 1;
    }

    // Flush fast-path entries immediately so UI populates right away
    if !batch.is_empty() {
        (ctx.on_batch)(std::mem::take(&mut batch));
    }

    // Queue candidates for Pass 2 XXH3 byte-progress hashing
    if !hash_pairs.is_empty() && !ctx.progress.cancel.load(Ordering::Relaxed) {
        if let Ok(mut guard) = ctx.candidates.lock() {
            for (name, rel, lm, rm) in hash_pairs {
                guard.push(HashCandidate {
                    left_path: left_dir.join(&name),
                    right_path: right_dir.join(&name),
                    rel_path: rel,
                    left_size: lm.size,
                    right_size: rm.size,
                });
            }
        }
    }

    // Recurse into subfolders in parallel
    if !tasks.is_empty() && !ctx.progress.cancel.load(Ordering::Relaxed) {
        if rel_prefix.is_empty() {
            tasks.sort_by_key(|t| {
                let is_game = match t {
                    SubTask::Pair(l, r, _rel) => {
                        fs::read_dir(l).ok().into_iter().flatten().flatten().any(|e| e.path().extension().and_then(|x| x.to_str()).map(|x| x.eq_ignore_ascii_case("uproject")).unwrap_or(false))
                            || fs::read_dir(r).ok().into_iter().flatten().flatten().any(|e| e.path().extension().and_then(|x| x.to_str()).map(|x| x.eq_ignore_ascii_case("uproject")).unwrap_or(false))
                    }
                    _ => false,
                };
                if is_game { 0u8 } else { 1u8 }
            });
        }
        let track_branch = rel_prefix.is_empty() || !rel_prefix.contains('/');
        if track_branch {
            ctx.progress
                .branches_total
                .fetch_add(tasks.len(), Ordering::Relaxed);
        }
        tasks.par_iter().for_each(|task| {
            match task {
                SubTask::Pair(l, r, rel) => walk_pair_parallel(l, r, rel, ctx),
                SubTask::OnlyLeft(l, rel) => walk_single_side(l, rel, true, ctx),
                SubTask::OnlyRight(r, rel) => walk_single_side(r, rel, false, ctx),
            }
            if track_branch {
                ctx.progress.branches_done.fetch_add(1, Ordering::Relaxed);
            }
        });
    }
}

/// Two-pass streaming lockstep compare with TRUE 0%–100% progress:
/// Pass 1 (0–40%): Parallel Win32 FindFirstFileExW discovery, streams size/left/right immediately.
/// Pass 2 (40–100%): Parallel XXH3 content verification with exact byte-level percentage.
/// Detects shared Unreal Engine game folders (immediate subdirs present in both roots
/// containing a *.uproject file) when both roots contain an Engine/ directory.
pub fn detect_shared_ue_game_dirs(left: &Path, right: &Path) -> Vec<String> {
    if !left.join("Engine").is_dir() || !right.join("Engine").is_dir() {
        return Vec::new();
    }
    let has_uproject = |dir: &Path| -> bool {
        fs::read_dir(dir)
            .ok()
            .into_iter()
            .flatten()
            .flatten()
            .any(|e| {
                e.path()
                    .extension()
                    .and_then(|x| x.to_str())
                    .map(|x| x.eq_ignore_ascii_case("uproject"))
                    .unwrap_or(false)
            })
    };
    let mut shared = Vec::new();
    if let Ok(entries) = fs::read_dir(left) {
        for entry in entries.flatten() {
            let p = entry.path();
            if !p.is_dir() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            if name.eq_ignore_ascii_case("Engine") || name.eq_ignore_ascii_case("Templates") {
                continue;
            }
            let rp = right.join(&name);
            if rp.is_dir() && (has_uproject(&p) || has_uproject(&rp)) {
                shared.push(name);
            }
        }
    }
    shared.sort_by_key(|a| a.to_ascii_lowercase());
    shared
}

pub fn compare_projects_streaming(
    left_dir: &str,
    right_dir: &str,
    ignore_noise: bool,
    verify_hash: bool,
    ignore_eol: bool,
    include_identical: bool,
    game_only: bool,
    progress: &CompareProgress,
    on_batch: impl Fn(Vec<CompareEntry>) + Sync,
) -> Result<CompareStats, String> {
    let t0 = Instant::now();
    progress.reset();

    let left_path = Path::new(left_dir.trim());
    let right_path = Path::new(right_dir.trim());

    if !left_path.is_dir() {
        progress.phase.store(PHASE_DONE, Ordering::Relaxed);
        return Err(format!("Project A folder not found: {}", left_dir.trim()));
    }
    if !right_path.is_dir() {
        progress.phase.store(PHASE_DONE, Ordering::Relaxed);
        return Err(format!("Project B folder not found: {}", right_dir.trim()));
    }

    let ignores: &[&str] = if ignore_noise {
        DEFAULT_IGNORES
    } else {
        &[".git"]
    };

    let mut ignore_rules = crate::p4ignore::IgnoreRules::default();
    if ignore_noise {
        for r in [
            crate::p4ignore::IgnoreRules::load_from_root(left_path),
            crate::p4ignore::IgnoreRules::load_from_root(right_path),
        ] {
            ignore_rules.extend(r);
        }
        ignore_rules.parse_str("*.sln\n*.slnx\n.vsconfig\n*.suo\n*.user\n");
    }

    let candidates = Mutex::new(Vec::<HashCandidate>::new());
    let ctx = ScanCtx {
        ignores,
        ignore_rules: &ignore_rules,
        verify_hash,
        ignore_eol,
        include_identical,
        progress,
        candidates: &candidates,
        on_batch: &on_batch,
    };

    // Pass 1: Discovery (when Game-Only is on and both roots are UE workspaces, scope to shared *.uproject dirs)
    let shared_games = if game_only {
        detect_shared_ue_game_dirs(left_path, right_path)
    } else {
        Vec::new()
    };
    if !shared_games.is_empty() {
        progress
            .branches_total
            .store(shared_games.len(), Ordering::Relaxed);
        for g in &shared_games {
            walk_pair_parallel(&left_path.join(g), &right_path.join(g), g, &ctx);
            progress.branches_done.fetch_add(1, Ordering::Relaxed);
        }
    } else {
        walk_pair_parallel(left_path, right_path, "", &ctx);
    }

    // Pass 2: XXH3 content comparison on queued candidates (40% -> 100%)
    let pending = candidates
        .lock()
        .map(|mut g| std::mem::take(&mut *g))
        .unwrap_or_default();
    if !pending.is_empty() && !progress.cancel.load(Ordering::Relaxed) {
        let total_bytes: u64 = pending.iter().map(|c| c.left_size.max(c.right_size)).sum();
        progress
            .hash_total_files
            .store(pending.len(), Ordering::Relaxed);
        progress
            .hash_total_bytes
            .store(total_bytes, Ordering::Relaxed);
        progress.phase.store(PHASE_HASHING, Ordering::Relaxed);

        pending.par_chunks(64).for_each(|chunk| {
            if progress.cancel.load(Ordering::Relaxed) {
                return;
            }
            let mut batch = Vec::with_capacity(chunk.len());
            for c in chunk {
                if progress.cancel.load(Ordering::Relaxed) {
                    break;
                }
                let is_bin = is_binary_ext(&c.rel_path);
                let status = if files_identical_content(
                    &c.left_path,
                    &c.right_path,
                    c.left_size,
                    c.right_size,
                    ignore_eol,
                    is_bin,
                ) {
                    CompareStatus::Identical
                } else if is_bin {
                    CompareStatus::BinaryDiff
                } else {
                    CompareStatus::Modified
                };
                record_and_push(
                    &ctx,
                    &mut batch,
                    CompareEntry {
                        rel_path: c.rel_path.clone(),
                        status,
                        left_size: Some(c.left_size),
                        right_size: Some(c.right_size),
                    },
                );
                progress.hash_done_files.fetch_add(1, Ordering::Relaxed);
                progress
                    .hash_done_bytes
                    .fetch_add(c.left_size.max(c.right_size), Ordering::Relaxed);
            }
            if !batch.is_empty() {
                (ctx.on_batch)(batch);
            }
        });
    }

    progress.phase.store(PHASE_DONE, Ordering::Relaxed);
    Ok(progress.snapshot_stats(t0.elapsed().as_millis()))
}

/// Convenience synchronous compare (used by MCP tools and unit tests).
pub fn compare_projects(
    left_dir: &str,
    right_dir: &str,
    ignore_noise: bool,
    verify_hash: bool,
    include_identical: bool,
) -> CompareResult {
    let progress = CompareProgress::default();
    let collected = std::sync::Mutex::new(Vec::<CompareEntry>::new());

    match compare_projects_streaming(
        left_dir,
        right_dir,
        ignore_noise,
        verify_hash,
        true,
        include_identical,
        false,
        &progress,
        |batch| {
            if let Ok(mut guard) = collected.lock() {
                guard.extend(batch);
            }
        },
    ) {
        Ok(stats) => {
            let mut entries = collected.into_inner().unwrap_or_default();
            entries.par_sort_unstable_by(|a, b| a.rel_path.cmp(&b.rel_path));
            CompareResult {
                entries,
                stats,
                error: None,
            }
        }
        Err(err) => CompareResult {
            entries: vec![],
            stats: CompareStats::default(),
            error: Some(err),
        },
    }
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct FolderDeltaSummary {
    pub folder: String,
    pub modified: usize,
    pub only_left: usize,
    pub only_right: usize,
    pub binary_diff: usize,
    pub total_changed: usize,
}

pub fn summarize_changed_folders(entries: &[CompareEntry]) -> Vec<FolderDeltaSummary> {
    let mut map: BTreeMap<String, FolderDeltaSummary> = BTreeMap::new();
    for e in entries {
        if !e.status.is_changed() {
            continue;
        }
        let folder = e
            .rel_path
            .rsplit_once('/')
            .map(|(dir, _)| dir.to_string())
            .unwrap_or_else(|| "(root)".into());
        let slot = map
            .entry(folder.clone())
            .or_insert_with(|| FolderDeltaSummary {
                folder,
                ..Default::default()
            });
        match e.status {
            CompareStatus::Modified => slot.modified += 1,
            CompareStatus::OnlyLeft => slot.only_left += 1,
            CompareStatus::OnlyRight => slot.only_right += 1,
            CompareStatus::BinaryDiff => slot.binary_diff += 1,
            CompareStatus::Identical => {}
        }
        slot.total_changed += 1;
    }
    map.into_values().collect()
}

