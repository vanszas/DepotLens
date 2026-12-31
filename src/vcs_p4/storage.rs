use super::*;

#[derive(Debug, Clone, Default)]

pub struct P4IgnoreStatus {
    pub configured_value: String,
    pub detected_file: Option<String>,
    pub missing_recommended_rules: Vec<String>,
}

pub fn check_p4ignore_status(cfg: &P4Config) -> P4IgnoreStatus {
    let mut st = P4IgnoreStatus::default();
    if let Ok(out) = run_p4(cfg, &["set", "P4IGNORE"]) {
        for line in out.lines() {
            if let Some(rest) = line.trim().strip_prefix("P4IGNORE=") {
                st.configured_value = rest
                    .split(" (")
                    .next()
                    .unwrap_or(rest)
                    .trim()
                    .to_string();
                break;
            }
        }
    }
    let root = Path::new(cfg.workspace_dir.trim());
    if root.is_dir() {
        for cand in [".p4ignore", ".p4ignore.txt"] {
            let p = root.join(cand);
            if p.is_file() {
                st.detected_file = Some(cand.to_string());
                if let Ok(txt) = std::fs::read_to_string(&p) {
                    let low = txt.to_ascii_lowercase();
                    if !low.contains("/package/*") && !low.contains("package/") {
                        st.missing_recommended_rules.push("/Package/*".into());
                    }
                    if !low.contains("*.ipa") {
                        st.missing_recommended_rules.push("*.ipa".into());
                    }
                }
                break;
            }
        }
    }
    st
}

pub fn set_p4ignore_value(cfg: &P4Config, dev_mode: bool, filename: &str) -> Result<String, String> {
    require_dev(dev_mode)?;
    let spec = format!("P4IGNORE={}", filename.trim());
    run_p4(cfg, &["set", &spec])
}

pub fn append_p4ignore_rules(
    ws_root: &Path,
    filename: &str,
    dev_mode: bool,
    rules: &[String],
) -> Result<String, String> {
    require_dev(dev_mode)?;
    if rules.is_empty() {
        return Ok("No rules to add.".into());
    }
    let path = ws_root.join(filename);
    if let Ok(meta) = std::fs::metadata(&path) {
        let mut perms = meta.permissions();
        if perms.readonly() {
            perms.set_readonly(false);
            let _ = std::fs::set_permissions(&path, perms);
        }
    }
    let mut content = std::fs::read_to_string(&path).unwrap_or_default();
    if !content.is_empty() && !content.ends_with('\n') {
        content.push('\n');
    }
    for r in rules {
        content.push_str(r);
        content.push('\n');
    }
    std::fs::write(&path, content).map_err(|e| format!("Failed writing {}: {e}", path.display()))?;
    Ok(format!("Added {} rule(s) to {filename}", rules.len()))
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct StorageFolderStat {
    pub name: String,
    pub path: std::path::PathBuf,
    pub size_bytes: u64,
    pub file_count: usize,
    pub is_build_temp: bool,
    pub is_file: bool,
    #[serde(default)]
    pub upload_bytes: u64,
    #[serde(default)]
    pub ignored_bytes: u64,
    #[serde(default)]
    pub is_ignored: bool,
    #[serde(default)]
    pub left_size_bytes: Option<u64>,
    #[serde(default)]
    pub left_file_count: usize,
}

pub(super) fn is_temp_dir_name(low: &str) -> bool {
    matches!(
        low,
        "package" | "saved" | "intermediate" | "deriveddatacache" | "binaries" | ".vs" | "target" | "node_modules"
    )
}

pub(super) fn is_ancestor_ignored(dir: &Path, ws_root: &Path, ignore: &crate::p4ignore::IgnoreRules) -> bool {
    let Ok(rel) = dir.strip_prefix(ws_root) else {
        return false;
    };
    let s = rel.to_string_lossy().replace('\\', "/");
    if s.is_empty() {
        return false;
    }
    let mut acc = String::new();
    for seg in s.split('/').filter(|p| !p.is_empty()) {
        if !acc.is_empty() {
            acc.push('/');
        }
        acc.push_str(seg);
        if ignore.is_ignored(&acc, true) {
            return true;
        }
    }
    false
}

pub(super) fn dir_size_recursive(
    path: &Path,
    ws_root: &Path,
    ignore: &crate::p4ignore::IgnoreRules,
    parent_ignored: bool,
) -> (u64, u64, u64, usize) {
    let Ok(rd) = std::fs::read_dir(path) else {
        return (0, 0, 0, 0);
    };
    let mut total_bytes = 0u64;
    let mut upload_bytes = 0u64;
    let mut ignored_bytes = 0u64;
    let mut total_files = 0usize;
    for entry in rd.flatten() {
        let p = entry.path();
        if let Ok(ft) = entry.file_type() {
            if ft.is_dir() {
                let ig = if parent_ignored {
                    true
                } else {
                    let rel = rel_display_name(&p, ws_root);
                    ignore.is_ignored(&rel, true)
                };
                let (tb, ub, ib, c) = dir_size_recursive(&p, ws_root, ignore, ig);
                total_bytes += tb;
                upload_bytes += ub;
                ignored_bytes += ib;
                total_files += c;
            } else if ft.is_file() {
                if let Ok(m) = entry.metadata() {
                    let len = m.len();
                    total_bytes += len;
                    total_files += 1;
                    let ig = if parent_ignored {
                        true
                    } else {
                        let rel = rel_display_name(&p, ws_root);
                        ignore.is_ignored(&rel, false)
                    };
                    if ig {
                        ignored_bytes += len;
                    } else {
                        upload_bytes += len;
                    }
                }
            }
        }
    }
    (total_bytes, upload_bytes, ignored_bytes, total_files)
}

pub(super) fn rel_display_name(path: &Path, ws_root: &Path) -> String {
    if let Ok(rel) = path.strip_prefix(ws_root) {
        let s = rel.to_string_lossy().replace('\\', "/");
        if !s.is_empty() {
            return s;
        }
    }
    path.file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| path.to_string_lossy().to_string())
}

pub fn scan_directory_breakdown(dir: &Path, ws_root: &Path) -> Vec<StorageFolderStat> {
    let done = std::sync::atomic::AtomicUsize::new(0);
    let total = std::sync::atomic::AtomicUsize::new(0);
    scan_directory_breakdown_progress(dir, ws_root, &done, &total)
}

pub fn scan_directory_breakdown_progress(
    dir: &Path,
    ws_root: &Path,
    done: &std::sync::atomic::AtomicUsize,
    total: &std::sync::atomic::AtomicUsize,
) -> Vec<StorageFolderStat> {
    use rayon::prelude::*;
    use std::sync::atomic::Ordering;
    if !dir.is_dir() {
        return Vec::new();
    }
    let ignore = crate::p4ignore::IgnoreRules::load_from_root_with_children(ws_root);
    let dir_ignored = is_ancestor_ignored(dir, ws_root, &ignore);
    let mut sub_dirs: Vec<(String, std::path::PathBuf, bool, bool)> = Vec::new();
    let mut files: Vec<StorageFolderStat> = Vec::new();
    if let Ok(rd) = std::fs::read_dir(dir) {
        for entry in rd.flatten() {
            let p = entry.path();
            let Ok(ft) = entry.file_type() else {
                continue;
            };
            let fname = entry.file_name().to_string_lossy().to_string();
            let low = fname.to_ascii_lowercase();
            if low == ".git" {
                continue;
            }
            let rel = rel_display_name(&p, ws_root);
            if ft.is_dir() {
                let ig = dir_ignored || ignore.is_ignored(&rel, true);
                sub_dirs.push((rel, p, is_temp_dir_name(&low), ig));
            } else if ft.is_file() {
                if let Ok(m) = entry.metadata() {
                    let size_bytes = m.len();
                    if size_bytes > 0 {
                        let ig = dir_ignored || ignore.is_ignored(&rel, false);
                        files.push(StorageFolderStat {
                            name: rel,
                            path: p,
                            size_bytes,
                            file_count: 1,
                            is_build_temp: false,
                            is_file: true,
                            upload_bytes: if ig { 0 } else { size_bytes },
                            ignored_bytes: if ig { size_bytes } else { 0 },
                            is_ignored: ig,
                            left_size_bytes: None,
                            left_file_count: 0,
                        });
                    }
                }
            }
        }
    }
    total.store(sub_dirs.len(), Ordering::Relaxed);
    done.store(0, Ordering::Relaxed);
    let mut stats: Vec<StorageFolderStat> = sub_dirs
        .into_par_iter()
        .map(|(name, path, is_build_temp, ig)| {
            let (size_bytes, upload_bytes, ignored_bytes, file_count) =
                dir_size_recursive(&path, ws_root, &ignore, ig);
            done.fetch_add(1, Ordering::Relaxed);
            StorageFolderStat {
                name,
                path,
                size_bytes,
                file_count,
                is_build_temp,
                is_file: false,
                upload_bytes,
                ignored_bytes,
                is_ignored: ig || upload_bytes == 0,
                left_size_bytes: None,
                left_file_count: 0,
            }
        })
        .filter(|s| s.size_bytes > 0)
        .collect();
    stats.extend(files);
    stats.sort_by(|a, b| b.size_bytes.cmp(&a.size_bytes));
    stats
}

pub fn scan_workspace_build_storage(ws_root: &Path) -> Vec<StorageFolderStat> {
    scan_directory_breakdown(ws_root, ws_root)
}

pub(super) fn dir_size_plain(path: &Path) -> (u64, usize) {
    let Ok(rd) = std::fs::read_dir(path) else {
        return (0, 0);
    };
    let mut total_bytes = 0u64;
    let mut total_files = 0usize;
    for entry in rd.flatten() {
        let p = entry.path();
        if let Ok(ft) = entry.file_type() {
            if ft.is_dir() {
                let (b, c) = dir_size_plain(&p);
                total_bytes += b;
                total_files += c;
            } else if ft.is_file() {
                if let Ok(m) = entry.metadata() {
                    total_bytes += m.len();
                    total_files += 1;
                }
            }
        }
    }
    (total_bytes, total_files)
}

pub fn scan_compare_directory_breakdown_progress(
    rel_dir: &str,
    left_root: &Path,
    right_root: &Path,
    done: &std::sync::atomic::AtomicUsize,
    total: &std::sync::atomic::AtomicUsize,
) -> Vec<StorageFolderStat> {
    use rayon::prelude::*;
    use std::collections::BTreeMap;
    use std::sync::atomic::Ordering;

    let norm_rel = rel_dir.trim().trim_matches(&['/', '\\'][..]).replace('\\', "/");
    let left_dir = if norm_rel.is_empty() {
        left_root.to_path_buf()
    } else {
        left_root.join(&norm_rel)
    };
    let right_dir = if norm_rel.is_empty() {
        right_root.to_path_buf()
    } else {
        right_root.join(&norm_rel)
    };

    let mut entries: BTreeMap<String, (String, Option<std::path::PathBuf>, Option<std::path::PathBuf>, bool)> =
        BTreeMap::new();

    for (side, dir) in [(0u8, &left_dir), (1u8, &right_dir)] {
        let Ok(rd) = std::fs::read_dir(dir) else {
            continue;
        };
        for entry in rd.flatten() {
            let p = entry.path();
            let Ok(ft) = entry.file_type() else {
                continue;
            };
            let fname = entry.file_name().to_string_lossy().to_string();
            let low = fname.to_ascii_lowercase();
            if low == ".git" {
                continue;
            }
            let is_file = ft.is_file();
            if !is_file && !ft.is_dir() {
                continue;
            }
            let slot = entries
                .entry(low)
                .or_insert_with(|| (fname, None, None, is_file));
            if side == 0 {
                slot.1 = Some(p);
            } else {
                slot.2 = Some(p);
            }
            slot.3 = is_file;
        }
    }

    let items: Vec<_> = entries.into_values().collect();
    total.store(items.len(), Ordering::Relaxed);
    done.store(0, Ordering::Relaxed);
    let mut stats: Vec<StorageFolderStat> = items
        .into_par_iter()
        .map(|(fname, left_opt, right_opt, is_file)| {
            let (lb, lf) = match &left_opt {
                Some(p) if is_file => (std::fs::metadata(p).map(|m| m.len()).unwrap_or(0), 1),
                Some(p) => dir_size_plain(p),
                None => (0, 0),
            };
            let (rb, rf) = match &right_opt {
                Some(p) if is_file => (std::fs::metadata(p).map(|m| m.len()).unwrap_or(0), 1),
                Some(p) => dir_size_plain(p),
                None => (0, 0),
            };
            done.fetch_add(1, Ordering::Relaxed);
            let rel_name = if norm_rel.is_empty() {
                fname.clone()
            } else {
                format!("{norm_rel}/{fname}")
            };
            let path = right_opt.or(left_opt).unwrap_or_default();
            let low = fname.to_ascii_lowercase();
            StorageFolderStat {
                name: rel_name,
                path,
                size_bytes: rb,
                file_count: rf,
                is_build_temp: !is_file && is_temp_dir_name(&low),
                is_file,
                upload_bytes: rb,
                ignored_bytes: 0,
                is_ignored: false,
                left_size_bytes: Some(lb),
                left_file_count: lf,
            }
        })
        .filter(|s| s.size_bytes > 0 || s.left_size_bytes.unwrap_or(0) > 0)
        .collect();

    stats.sort_by(|a, b| {
        let da = a.size_bytes.abs_diff(a.left_size_bytes.unwrap_or(0));
        let db = b.size_bytes.abs_diff(b.left_size_bytes.unwrap_or(0));
        db.cmp(&da)
            .then_with(|| b.size_bytes.max(b.left_size_bytes.unwrap_or(0)).cmp(&a.size_bytes.max(a.left_size_bytes.unwrap_or(0))))
    });
    stats
}

