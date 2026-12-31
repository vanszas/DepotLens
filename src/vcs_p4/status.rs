use super::*;

pub(super) fn detect_code_asset_scopes(cfg: &P4Config) -> Vec<String> {
    let root_str = cfg.workspace_dir.trim();
    if root_str.is_empty() {
        return if !cfg.client.trim().is_empty() {
            vec![format!("//{}/...", cfg.client.trim())]
        } else {
            vec!["...".to_string()]
        };
    }
    let root = Path::new(root_str);
    let mut scopes = Vec::new();
    let targets = ["Source", "Content", "Config", "Plugins"];

    // 1. Directly inside workspace root (if user pointed at MyGame\ or Engine\)
    for t in targets {
        let p = root.join(t);
        if p.is_dir() {
            scopes.push(format!("{}/...", p.to_string_lossy().trim_end_matches(&['\\', '/'][..])));
        }
    }

    // 2. Include Engine code/config/plugins if present (mapped in UE5 streams like //UE5/Main)
    let eng = root.join("Engine");
    if eng.is_dir() {
        for t in ["Source", "Config", "Plugins"] {
            let p = eng.join(t);
            if p.is_dir() {
                scopes.push(format!("{}/...", p.to_string_lossy().trim_end_matches(&['\\', '/'][..])));
            }
        }
    }

    // 3. Also include immediate *.uproject subfolders (e.g. MyGame\)
    if let Ok(entries) = std::fs::read_dir(root) {
        for e in entries.flatten() {
            let dir = e.path();
            if !dir.is_dir() {
                continue;
            }
            let has_uproject = std::fs::read_dir(&dir)
                .ok()
                .map(|sub| {
                    sub.flatten()
                        .any(|f| f.path().extension().and_then(|s| s.to_str()).is_some_and(|x| x.eq_ignore_ascii_case("uproject")))
                })
                .unwrap_or(false);
            if has_uproject {
                for t in targets {
                    let p = dir.join(t);
                    if p.is_dir() {
                        scopes.push(format!("{}/...", p.to_string_lossy().trim_end_matches(&['\\', '/'][..])));
                    }
                }
            }
        }
    }

    if scopes.is_empty() {
        let clean = root_str.trim_end_matches(&['\\', '/'][..]);
        scopes.push(format!("{clean}/..."));
    }
    scopes
}

/// Stream unopened code+asset changes honoring `.p4ignore.txt` / `.p4ignore`
/// per scope with real monotonic progress and zero stderr pipe deadlock.
pub fn stream_status_lines(
    cfg: &P4Config,
    scope_dir: Option<&str>,
    code_only: bool,
    cancel: &std::sync::atomic::AtomicBool,
    progress_done: &std::sync::atomic::AtomicUsize,
    progress_total: &std::sync::atomic::AtomicUsize,
    on_line: impl Fn(String) + Sync,
) -> Result<usize, String> {
    use rayon::prelude::*;
    use std::collections::HashSet;
    use std::io::{BufRead, BufReader};
    use std::path::PathBuf;
    use std::process::Stdio;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering};

    let root_path = Path::new(cfg.workspace_dir.trim());
    let root_norm = cfg
        .workspace_dir
        .trim()
        .trim_end_matches(['\\', '/'])
        .to_ascii_lowercase();

    let (p4_scope, walk_root): (String, PathBuf) =
        if let Some(sub) = scope_dir.map(str::trim).filter(|s| !s.is_empty()) {
            let sub_norm = sub.trim_end_matches(['\\', '/']);
            if !root_norm.is_empty()
                && sub_norm.to_ascii_lowercase().starts_with(&root_norm)
                && sub_norm.len() > root_norm.len()
            {
                let rel = sub_norm[root_norm.len()..]
                    .trim_start_matches(['\\', '/'])
                    .replace('\\', "/");
                if !rel.is_empty() {
                    (format!("{rel}/..."), PathBuf::from(sub_norm))
                } else {
                    ("...".to_string(), root_path.to_path_buf())
                }
            } else {
                ("...".to_string(), root_path.to_path_buf())
            }
        } else {
            ("...".to_string(), root_path.to_path_buf())
        };

    let ignore = if !cfg.workspace_dir.trim().is_empty() && root_path.is_dir() {
        crate::p4ignore::IgnoreRules::load_from_root_with_children(root_path)
    } else {
        crate::p4ignore::IgnoreRules::default()
    };

    let make_p4_cmd = || {
        let mut cmd = Command::new("p4");
        if !cfg.workspace_dir.trim().is_empty() && root_path.is_dir() {
            cmd.current_dir(root_path);
        }
        if !cfg.port.trim().is_empty() {
            cmd.arg("-p").arg(cfg.port.trim());
        }
        if !cfg.user.trim().is_empty() {
            cmd.arg("-u").arg(cfg.user.trim());
        }
        if !cfg.client.trim().is_empty() {
            cmd.arg("-c").arg(cfg.client.trim());
        }
        cmd.stdout(Stdio::piped()).stderr(Stdio::null());
        #[cfg(windows)]
        cmd.creation_flags(CREATE_NO_WINDOW);
        cmd
    };

    let to_rel = |raw: &str| -> String {
        let t = raw.trim();
        if !cfg.workspace_dir.trim().is_empty() && !t.starts_with("//") {
            let norm = t.replace('\\', "/");
            let root_fwd = cfg
                .workspace_dir
                .trim()
                .trim_end_matches(['\\', '/'])
                .replace('\\', "/");
            if norm.len() > root_fwd.len()
                && norm[..root_fwd.len()].eq_ignore_ascii_case(&root_fwd)
            {
                return norm[root_fwd.len()..].trim_start_matches('/').to_string();
            }
            norm
        } else if let Some(after_slashes) = t.strip_prefix("//") {
            let mut parts = after_slashes.splitn(3, '/');
            let _ = parts.next();
            let _ = parts.next();
            parts.next().unwrap_or(after_slashes).to_string()
        } else {
            t.replace('\\', "/")
        }
    };

    progress_done.store(0, Ordering::Relaxed);
    progress_total.store(4, Ordering::Relaxed);

    let found = AtomicUsize::new(0);
    let seen_emitted = Mutex::new(HashSet::<String>::new());
    let have_set = Mutex::new(HashSet::<String>::new());
    let have_entries = Mutex::new(Vec::<(String, String)>::new());

    let emit_unique = |prefix: &str, rel: String, raw_path: &str| {
        if rel.is_empty() || ignore.is_ignored(&rel, false) {
            return;
        }
        if code_only && !crate::compare::is_code_ext(&rel) {
            return;
        }
        let key = rel.to_ascii_lowercase();
        let inserted = if let Ok(mut g) = seen_emitted.lock() {
            g.insert(key)
        } else {
            false
        };
        if inserted {
            found.fetch_add(1, Ordering::Relaxed);
            on_line(format!("{prefix} {raw_path}"));
        }
    };

    // Run 2 fast P4 queries in parallel: p4 opened (~1s) + p4 have (~5.4s for 319k files)
    std::thread::scope(|s| {
        let p4_scope_ref = p4_scope.as_str();

        // 1. p4 opened (checked-out / opened files)
        s.spawn(|| {
            if !cancel.load(Ordering::Relaxed) {
                let mut cmd = make_p4_cmd();
                cmd.args(["opened", p4_scope_ref]);
                if let Ok(mut child) = cmd.spawn() {
                    if let Some(stdout) = child.stdout.take() {
                        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                            if cancel.load(Ordering::Relaxed) {
                                let _ = child.kill();
                                break;
                            }
                            let t = line.trim();
                            if let Some((path_rev, desc)) = t.split_once(" - ") {
                                let dp = path_rev
                                    .rsplit_once('#')
                                    .map(|(p, _)| p)
                                    .unwrap_or(path_rev)
                                    .trim();
                                let prefix = if desc.contains("add") {
                                    "A"
                                } else if desc.contains("delete") {
                                    "D"
                                } else {
                                    "M"
                                };
                                emit_unique(prefix, to_rel(dp), dp);
                            }
                        }
                    }
                    let _ = child.wait();
                }
            }
            progress_done.fetch_add(1, Ordering::Relaxed);
        });

        // 2. p4 have (tracked local paths for fast parallel M/D/A detection)
        s.spawn(|| {
            let mut local_have = HashSet::<String>::new();
            let mut local_entries = Vec::<(String, String)>::new();
            if !cancel.load(Ordering::Relaxed) {
                let mut cmd = make_p4_cmd();
                cmd.args(["have", p4_scope_ref]);
                if let Ok(mut child) = cmd.spawn() {
                    if let Some(stdout) = child.stdout.take() {
                        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                            if cancel.load(Ordering::Relaxed) {
                                let _ = child.kill();
                                break;
                            }
                            let t = line.trim();
                            let local_p = t.find('#').and_then(|hi| t[hi..].split_once(" - ").map(|(_, lp)| lp));
                            if let Some(local_p) = local_p {
                                let rel = to_rel(local_p);
                                if !rel.is_empty() {
                                    local_have.insert(rel.to_ascii_lowercase());
                                    local_entries.push((local_p.to_string(), rel));
                                }
                            }
                        }
                    }
                    let _ = child.wait();
                }
            }
            if let Ok(mut g) = have_set.lock() {
                *g = local_have;
            }
            if let Ok(mut g) = have_entries.lock() {
                *g = local_entries;
            }
            progress_done.fetch_add(1, Ordering::Relaxed);
        });
    });

    // 3. Parallel rayon metadata check on all tracked files (replaces slow single-threaded p4 diff -se/-sd!)
    if !cancel.load(Ordering::Relaxed) {
        let entries = have_entries.into_inner().unwrap_or_default();
        entries.par_iter().for_each(|(local_path, rel)| {
            if cancel.load(Ordering::Relaxed) {
                return;
            }
            if rel.is_empty() || ignore.is_ignored(rel, false) {
                return;
            }
            if code_only && !crate::compare::is_code_ext(rel) {
                return;
            }
            match std::fs::metadata(local_path) {
                Err(_) => {
                    emit_unique("D", rel.clone(), local_path);
                }
                Ok(meta) => {
                    if !meta.permissions().readonly() {
                        emit_unique("M", rel.clone(), local_path);
                    }
                }
            }
        });
    }
    progress_done.fetch_add(1, Ordering::Relaxed);

    // 5. Fast local parallel walk for untracked (A) files
    if !cancel.load(Ordering::Relaxed) && walk_root.is_dir() {
        let tracked = have_set.into_inner().unwrap_or_default();
        fn walk_untracked(
            dir: &Path,
            root_path: &Path,
            code_only: bool,
            ignore: &crate::p4ignore::IgnoreRules,
            tracked: &HashSet<String>,
            cancel: &std::sync::atomic::AtomicBool,
            emit_unique: &(dyn Fn(&str, String, &str) + Sync),
        ) {
            if cancel.load(Ordering::Relaxed) {
                return;
            }
            let Ok(rd) = std::fs::read_dir(dir) else {
                return;
            };
            let mut subdirs = Vec::new();
            for entry in rd.flatten() {
                let name_os = entry.file_name();
                let name = name_os.to_string_lossy();
                let path = entry.path();
                let is_dir = path.is_dir();
                if is_dir {
                    let low = name.to_ascii_lowercase();
                    if matches!(
                        low.as_str(),
                        "intermediate"
                            | "binaries"
                            | "saved"
                            | "package"
                            | ".git"
                            | ".vs"
                            | "deriveddatacache"
                            | "target"
                            | "node_modules"
                            | "__pycache__"
                            | ".venv"
                    ) || (code_only && low == "content")
                    {
                        continue;
                    }
                }
                let rel = path
                    .strip_prefix(root_path)
                    .map(|p| p.to_string_lossy().replace('\\', "/"))
                    .unwrap_or_default();
                if rel.is_empty() || ignore.is_ignored(&rel, is_dir) {
                    continue;
                }
                if is_dir {
                    subdirs.push(path);
                } else {
                    if code_only && !crate::compare::is_code_ext(&rel) {
                        continue;
                    }
                    let low_rel = rel.to_ascii_lowercase();
                    if !tracked.contains(&low_rel) {
                        emit_unique("A", rel.clone(), &path.to_string_lossy());
                    }
                }
            }
            subdirs.par_iter().for_each(|sub| {
                walk_untracked(sub, root_path, code_only, ignore, tracked, cancel, emit_unique);
            });
        }

        walk_untracked(
            &walk_root,
            root_path,
            code_only,
            &ignore,
            &tracked,
            cancel,
            &emit_unique,
        );
    }
    progress_done.fetch_add(1, Ordering::Relaxed);

    Ok(found.load(Ordering::Relaxed))
}

/// Fast synchronous wrapper (used by MCP tool).
pub fn read_status_lines(cfg: &P4Config) -> Result<Vec<String>, String> {
    let cancel = std::sync::atomic::AtomicBool::new(false);
    let done = std::sync::atomic::AtomicUsize::new(0);
    let total = std::sync::atomic::AtomicUsize::new(0);
    let collected = std::sync::Mutex::new(Vec::new());
    stream_status_lines(cfg, None, false, &cancel, &done, &total, |line| {
        if let Ok(mut g) = collected.lock() {
            g.push(line);
        }
    })?;
    Ok(collected.into_inner().unwrap_or_default())
}

pub fn read_changelist_detail(cfg: &P4Config, cl_number: &str) -> String {
    run_p4(cfg, &["describe", "-s", cl_number])
        .unwrap_or_else(|e| format!("Error describing CL {cl_number}: {e}"))
}

#[derive(Debug, Clone)]
pub struct P4DescribeFile {
    pub depot_path: String,
    pub rev: usize,
    pub action: String,
}

/// Parse affected files from `p4 describe -s <cl>` output:
/// `... //depot/path/file.cpp#5 edit`
pub fn parse_describe_files(describe_text: &str) -> Vec<P4DescribeFile> {
    let mut out = Vec::new();
    for line in describe_text.lines() {
        let Some(rest) = line.strip_prefix("... ") else {
            continue;
        };
        let Some((path_rev, action)) = rest.rsplit_once(' ') else {
            continue;
        };
        let (depot_path, rev_str) = path_rev.rsplit_once('#').unwrap_or((path_rev, "1"));
        let rev = rev_str.trim().parse::<usize>().unwrap_or(1);
        out.push(P4DescribeFile {
            depot_path: depot_path.trim().to_string(),
            rev,
            action: action.trim().to_string(),
        });
    }
    out
}

/// Read Before (depot `#have`/`#head`) and After (local workspace file) for an opened file.
pub fn read_opened_before_after(cfg: &P4Config, depot_path: &str) -> Result<(String, String), String> {
    let clean = depot_path.split('#').next().unwrap_or(depot_path);
    let before = run_p4(cfg, &["print", "-q", &format!("{clean}#have")])
        .or_else(|_| run_p4(cfg, &["print", "-q", &format!("{clean}#head")]))
        .unwrap_or_default();

    let local_path = if Path::new(clean).is_file() {
        clean.to_string()
    } else if let Ok(where_out) = run_p4(cfg, &["where", clean]) {
        where_out
            .lines()
            .next()
            .and_then(|l| l.split_whitespace().last())
            .map(|s| s.to_string())
            .unwrap_or_else(|| clean.to_string())
    } else if let Some(after_slashes) = clean.strip_prefix("//") {
        let mut parts = after_slashes.splitn(3, '/');
        let _ = parts.next();
        let _ = parts.next();
        let rel = parts.next().unwrap_or(after_slashes);
        Path::new(cfg.workspace_dir.trim()).join(rel).to_string_lossy().to_string()
    } else {
        clean.to_string()
    };

    let after = std::fs::read_to_string(&local_path)
        .unwrap_or_else(|_| String::new());
    Ok((before, after))
}

/// Read Before (`#rev-1`) and After (`#rev`) straight from Perforce depot for a CL file.
pub fn read_cl_file_before_after(
    cfg: &P4Config,
    depot_path: &str,
    rev: usize,
) -> Result<(String, String), String> {
    let clean = depot_path.split('#').next().unwrap_or(depot_path);
    let before = if rev <= 1 {
        String::new()
    } else {
        run_p4(cfg, &["print", "-q", &format!("{clean}#{}", rev - 1)]).unwrap_or_default()
    };
    let after = run_p4(cfg, &["print", "-q", &format!("{clean}#{rev}")]).unwrap_or_default();
    Ok((before, after))
}

pub fn read_file_diff(cfg: &P4Config, depot_or_local_path: &str) -> String {
    let clean = depot_or_local_path
        .split('#')
        .next()
        .unwrap_or(depot_or_local_path);
    run_p4(cfg, &["diff", "-du", clean])
        .map(|s| {
            if s.trim().is_empty() {
                "(No diff against depot head revision.)".into()
            } else {
                s
            }
        })
        .unwrap_or_else(|e| format!("Error running p4 diff: {e}"))
}
