use super::*;

pub const LARGE_FILE_WARN_BYTES: u64 = 10 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]

pub enum UploadGuardLevel {
    Safe,
    WarnLarge,
    HardBlock,
}

#[derive(Debug, Clone)]
pub struct UploadGuardItem {
    pub depot_path: String,
    pub action: String,
    pub local_path: Option<std::path::PathBuf>,
    pub size_bytes: u64,
    pub level: UploadGuardLevel,
    pub reason: String,
}

pub fn format_size_bytes(bytes: u64) -> String {
    if bytes >= 1024 * 1024 * 1024 {
        format!("{:.2} GB", bytes as f64 / (1024.0 * 1024.0 * 1024.0))
    } else if bytes >= 1024 * 1024 {
        format!("{:.2} MB", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} B")
    }
}

pub fn evaluate_upload_guard_with_ignore(
    ws_root: &Path,
    ignore: &crate::p4ignore::IgnoreRules,
    path: &str,
    size_bytes: u64,
) -> (UploadGuardLevel, String) {
    let clean = path.split('#').next().unwrap_or(path).replace('\\', "/");
    let ws_norm = ws_root.to_string_lossy().replace('\\', "/");
    let ws_trim = ws_norm.trim_end_matches('/');
    let rel = if !ws_trim.is_empty()
        && clean.len() >= ws_trim.len()
        && clean[..ws_trim.len()].eq_ignore_ascii_case(ws_trim)
    {
        clean[ws_trim.len()..].trim_start_matches('/').to_string()
    } else if let Some(after) = clean.strip_prefix("//") {
        after.splitn(3, '/').nth(2).unwrap_or("").to_string()
    } else {
        clean.trim_start_matches('/').to_string()
    };

    if !rel.is_empty() && ignore.is_ignored(&rel, false) {
        return (
            UploadGuardLevel::HardBlock,
            "Matched .p4ignore rule".to_string(),
        );
    }

    let low = rel.to_ascii_lowercase();
    for ext in [".ipa", ".apk", ".aab"] {
        if low.ends_with(ext) {
            return (
                UploadGuardLevel::HardBlock,
                format!("Forbidden package: {ext}"),
            );
        }
    }
    if size_bytes > LARGE_FILE_WARN_BYTES {
        return (
            UploadGuardLevel::WarnLarge,
            "Large file (> 10 MB)".to_string(),
        );
    }
    (UploadGuardLevel::Safe, String::new())
}

pub fn evaluate_upload_guard(depot_path: &str, size_bytes: u64) -> (UploadGuardLevel, String) {
    let clean = depot_path
        .split('#')
        .next()
        .unwrap_or(depot_path)
        .replace('\\', "/");
    let rel = if let Some(after) = clean.strip_prefix("//") {
        after.splitn(3, '/').nth(2).unwrap_or("")
    } else {
        clean.trim_start_matches('/')
    };
    let low = rel.to_ascii_lowercase();
    for dir_rule in ["package/", "saved/", "intermediate/", "deriveddatacache/"] {
        if low.starts_with(dir_rule) {
            return (
                UploadGuardLevel::HardBlock,
                format!("Forbidden root folder: {dir_rule}"),
            );
        }
    }
    for ext in [".ipa", ".apk", ".aab"] {
        if low.ends_with(ext) {
            return (
                UploadGuardLevel::HardBlock,
                format!("Forbidden extension: {ext}"),
            );
        }
    }
    if size_bytes > LARGE_FILE_WARN_BYTES {
        return (
            UploadGuardLevel::WarnLarge,
            "Large file (> 10 MB)".to_string(),
        );
    }
    (UploadGuardLevel::Safe, String::new())
}

pub fn resolve_local_path_for_depot(ws_root: &Path, depot_path: &str) -> Option<std::path::PathBuf> {
    let clean = depot_path.split('#').next().unwrap_or(depot_path).trim();
    if clean.is_empty() {
        return None;
    }
    if let Some(after) = clean.strip_prefix("//") {
        let mut parts = after.splitn(3, '/');
        let _depot = parts.next();
        let _stream = parts.next();
        let rel = parts.next()?;
        Some(ws_root.join(rel.replace('/', std::path::MAIN_SEPARATOR_STR)))
    } else {
        let p = std::path::PathBuf::from(clean);
        if p.is_absolute() {
            Some(p)
        } else {
            Some(ws_root.join(p))
        }
    }
}

pub fn inspect_paths_upload_guards(ws_root: &Path, paths: &[(String, String)]) -> Vec<UploadGuardItem> {
    use rayon::prelude::*;

    let ignore = crate::p4ignore::IgnoreRules::load_from_root_with_children(ws_root);
    paths
        .par_iter()
        .map(|(path, action)| {
            let local_path = resolve_local_path_for_depot(ws_root, path);
            let size_bytes = local_path
                .as_ref()
                .and_then(|p| std::fs::metadata(p).ok())
                .map(|m| m.len())
                .unwrap_or(0);
            let (level, reason) = evaluate_upload_guard_with_ignore(ws_root, &ignore, path, size_bytes);
            UploadGuardItem {
                depot_path: path.clone(),
                action: action.clone(),
                local_path,
                size_bytes,
                level,
                reason,
            }
        })
        .collect()
}

pub fn inspect_opened_upload_guards(ws_root: &Path, opened: &[P4OpenedFile]) -> Vec<UploadGuardItem> {
    let ignore = crate::p4ignore::IgnoreRules::load_from_root_with_children(ws_root);
    opened
        .iter()
        .map(|o| {
            let local_path = resolve_local_path_for_depot(ws_root, &o.depot_path);
            let size_bytes = local_path
                .as_ref()
                .and_then(|p| std::fs::metadata(p).ok())
                .map(|m| m.len())
                .unwrap_or(0);
            let (level, reason) =
                evaluate_upload_guard_with_ignore(ws_root, &ignore, &o.depot_path, size_bytes);
            UploadGuardItem {
                depot_path: o.depot_path.clone(),
                action: o.action.clone(),
                local_path,
                size_bytes,
                level,
                reason,
            }
        })
        .collect()
}

pub fn p4_revert_many(cfg: &P4Config, dev_mode: bool, paths: &[String]) -> Result<String, String> {
    require_dev(dev_mode)?;
    if paths.is_empty() {
        return Ok("No files to revert.".into());
    }
    let mut args = vec!["revert"];
    for p in paths {
        args.push(p.split('#').next().unwrap_or(p));
    }
    run_p4(cfg, &args)
}

pub fn p4_shelve_files(
    cfg: &P4Config,
    dev_mode: bool,
    description: &str,
    files: &[String],
) -> Result<String, String> {
    require_dev(dev_mode)?;
    if files.is_empty() {
        return run_p4(cfg, &["shelve"]);
    }
    let desc = if description.trim().is_empty() {
        "Draft shelf from Versioning"
    } else {
        description.trim()
    };
    let out = p4_new_changelist(cfg, dev_mode, desc)?;
    let cl_num = out
        .split_whitespace()
        .nth(1)
        .filter(|s| s.chars().all(|c| c.is_ascii_digit()))
        .ok_or_else(|| format!("Could not parse created CL from: {out}"))?
        .to_string();
    let mut reopen_args = vec!["reopen", "-c", cl_num.as_str()];
    for f in files {
        reopen_args.push(f.split('#').next().unwrap_or(f));
    }
    run_p4(cfg, &reopen_args)?;
    run_p4(cfg, &["shelve", "-c", cl_num.as_str()])
}
