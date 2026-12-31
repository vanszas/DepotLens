use super::*;

#[derive(Debug, Clone)]

pub struct NetworkBenchmarkResult {
    pub server: String,
    pub ping_ms: f64,
    pub single_mb_s: f64,
    pub parallel_mb_s: f64,
    pub note: String,
}

pub fn format_eta_secs(secs: f64) -> String {
    if !secs.is_finite() || secs <= 0.0 {
        return "--".to_string();
    }
    if secs < 1.0 {
        return "< 1s".to_string();
    }
    let total = secs.round() as u64;
    let h = total / 3600;
    let m = (total % 3600) / 60;
    let s = total % 60;
    if h > 0 {
        format!("{h}h {m}m")
    } else if m > 0 {
        format!("{m}m {s:02}s")
    } else {
        format!("{s}s")
    }
}

pub fn format_eta_human(secs: f64) -> String {
    if !secs.is_finite() || secs <= 0.0 {
        return "0 seconds".to_string();
    }
    if secs < 1.0 {
        return "< 1 second".to_string();
    }
    let total = secs.round() as u64;
    let h = total / 3600;
    let m = (total % 3600) / 60;
    let s = total % 60;
    if h > 0 {
        let h_lbl = if h == 1 { "hour" } else { "hours" };
        let m_lbl = if m == 1 { "minute" } else { "minutes" };
        if m > 0 {
            format!("{h} {h_lbl} {m} {m_lbl}")
        } else {
            format!("{h} {h_lbl}")
        }
    } else if m > 0 {
        let m_lbl = if m == 1 { "minute" } else { "minutes" };
        if s > 0 {
            format!("{m} {m_lbl} {s}s")
        } else {
            format!("{m} {m_lbl}")
        }
    } else {
        let s_lbl = if s == 1 { "second" } else { "seconds" };
        format!("{s} {s_lbl}")
    }
}

pub fn format_eta_hm(secs: f64) -> String {
    if !secs.is_finite() || secs <= 0.0 {
        return "0h 00m 00s".to_string();
    }
    let total = secs.round() as u64;
    let h = total / 3600;
    let m = (total % 3600) / 60;
    let s = total % 60;
    if h > 0 {
        format!("{h}h {m:02}m")
    } else if m > 0 {
        format!("0h {m:02}m {s:02}s")
    } else {
        format!("0h 00m {s:02}s")
    }
}

pub fn format_eta_avg_range(secs_base: f64) -> String {
    if !secs_base.is_finite() || secs_base <= 0.0 {
        return "0h 00m 00s".to_string();
    }
    let fast = secs_base * 0.85;
    let slow = secs_base * 1.35;
    let avg = (fast + slow) * 0.5;
    if avg < 60.0 {
        format!("~{}", format_eta_hm(avg))
    } else {
        format!(
            "~{} ({} - {})",
            format_eta_hm(avg),
            format_eta_hm(fast),
            format_eta_hm(slow)
        )
    }
}

pub fn generate_upload_description(items: &[&UploadGuardItem], batches: &[UploadBatch]) -> String {
    use std::collections::BTreeMap;

    if items.is_empty() {
        return "Update workspace files".to_string();
    }
    let mut add_total = 0usize;
    let mut edit_total = 0usize;
    let mut del_total = 0usize;
    let mut total_bytes = 0u64;
    let mut by_group: BTreeMap<String, (usize, usize, usize, Vec<String>)> = BTreeMap::new();

    for it in items {
        let act_low = it.action.to_ascii_lowercase();
        let is_add = act_low.contains("add") || act_low == "+";
        let is_del = act_low.contains("delete") || act_low == "-";
        if is_add {
            add_total += 1;
        } else if is_del {
            del_total += 1;
        } else {
            edit_total += 1;
        }
        total_bytes = total_bytes.saturating_add(it.size_bytes);
        let group = phase_group_key(&it.depot_path);
        let fname = it
            .depot_path
            .split('#')
            .next()
            .unwrap_or(&it.depot_path)
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or(&it.depot_path)
            .to_string();
        let entry = by_group.entry(group).or_insert((0, 0, 0, Vec::new()));
        if is_add {
            entry.0 += 1;
        } else if is_del {
            entry.2 += 1;
        } else {
            entry.1 += 1;
        }
        if entry.3.len() < 4 {
            entry.3.push(fname);
        }
    }

    let mut ranked: Vec<(&String, usize)> = by_group
        .iter()
        .map(|(k, v)| (k, v.0 + v.1 + v.2))
        .collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));

    let title = if ranked.len() == 1 {
        format!(
            "Update {} ({} files, {})",
            ranked[0].0,
            items.len(),
            format_size_bytes(total_bytes)
        )
    } else if ranked.len() <= 3 {
        let names = ranked
            .iter()
            .take(2)
            .map(|(k, _)| k.as_str())
            .collect::<Vec<_>>()
            .join(" & ");
        format!(
            "Update {} ({} files, {})",
            names,
            items.len(),
            format_size_bytes(total_bytes)
        )
    } else {
        format!(
            "Bulk update {} folders ({} files, {})",
            by_group.len(),
            items.len(),
            format_size_bytes(total_bytes)
        )
    };

    let mut lines = vec![title, String::new(), "Changes:".to_string()];
    for (i, (group, (a, e, d, names))) in by_group.iter().enumerate() {
        if i >= 12 {
            lines.push(format!("- ... and {} more folder(s)", by_group.len() - 12));
            break;
        }
        let count = a + e + d;
        let extra = if count > names.len() {
            format!(" (+{} more)", count - names.len())
        } else {
            String::new()
        };
        lines.push(format!(
            "- {group} ({count} files: +{a} M{e} -{d}): {}{extra}",
            names.join(", ")
        ));
    }
    lines.push(String::new());
    lines.push(format!(
        "Stats: +{add_total} added, {edit_total} modified, -{del_total} deleted | Phases: {} | Total: {}",
        batches.len().max(1),
        format_size_bytes(total_bytes)
    ));
    lines.join("\n")
}

pub fn estimate_upload_secs(
    file_count: usize,
    total_bytes: u64,
    phase_count: usize,
    speed_mb_s: f64,
) -> f64 {
    if file_count == 0 {
        return 0.0;
    }
    let transfer_secs = (total_bytes as f64 / (1024.0 * 1024.0)) / speed_mb_s.max(0.5);
    let overhead_secs = (file_count as f64 * 0.008) + (phase_count.max(1) as f64 * 1.5);
    transfer_secs + overhead_secs
}

pub fn benchmark_p4_network(cfg: &P4Config) -> Result<NetworkBenchmarkResult, String> {
    let mut rtts = Vec::new();
    let mut server = cfg.port.trim().to_string();
    let mut stream = String::new();
    for i in 0..2 {
        let t0 = std::time::Instant::now();
        let out = run_p4(cfg, &["info", "-s"])?;
        let ms = t0.elapsed().as_secs_f64() * 1000.0;
        rtts.push(ms);
        if i == 0 {
            for line in out.lines() {
                if server.is_empty() {
                    if let Some(v) = line.strip_prefix("Server address:") {
                        server = v.trim().to_string();
                    }
                }
                if let Some(v) = line.strip_prefix("Client stream:") {
                    stream = v.trim().to_string();
                }
            }
        }
    }
    let ping_ms = rtts.iter().copied().sum::<f64>() / rtts.len().max(1) as f64;
    let (mut single_mb_s, mut parallel_mb_s, mut note) = if ping_ms < 15.0 {
        (35.0, 80.0, "LAN baseline from P4 server RTT".to_string())
    } else if ping_ms < 40.0 {
        (15.0, 36.0, "Regional baseline from P4 server RTT".to_string())
    } else if ping_ms < 100.0 {
        (6.0, 14.0, "WAN/VPN baseline from P4 server RTT".to_string())
    } else {
        (2.5, 6.0, "High-latency baseline from P4 server RTT".to_string())
    };

    // Real stream-scoped transfer probe (never scans //...)
    if !stream.is_empty() {
        let scope = format!("{}/...", stream.trim_end_matches('/'));
        if let Ok(files_out) = run_p4(cfg, &["files", "-m", "5", &scope]) {
            if let Some(depot) = files_out
                .lines()
                .filter_map(|l| l.split_once('#').map(|(d, _)| d.trim()))
                .find(|d| !d.is_empty())
            {
                let t1 = std::time::Instant::now();
                if let Ok(data) = run_p4(cfg, &["print", "-q", depot]) {
                    let secs = t1.elapsed().as_secs_f64();
                    let bytes = data.len() as f64;
                    if bytes >= 32.0 * 1024.0 && secs > 0.005 {
                        let measured = (bytes / (1024.0 * 1024.0)) / secs;
                        if measured > 0.2 {
                            single_mb_s = measured.clamp(0.5, 120.0);
                            parallel_mb_s = (single_mb_s * 2.4).min(120.0);
                            note = "Measured via P4 server transfer".to_string();
                        }
                    }
                }
            }
        }
    }

    Ok(NetworkBenchmarkResult {
        server: if server.is_empty() { "default".into() } else { server },
        ping_ms,
        single_mb_s,
        parallel_mb_s,
        note,
    })
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct UploadBatch {
    pub index: usize,
    pub total: usize,
    pub label: String,
    pub files: Vec<String>,
    pub total_bytes: u64,
    pub add_count: usize,
    pub edit_count: usize,
    pub delete_count: usize,
    pub warn_count: usize,
}

pub(super) fn phase_group_key(depot_or_rel: &str) -> String {
    let clean = depot_or_rel
        .split('#')
        .next()
        .unwrap_or(depot_or_rel)
        .replace('\\', "/");
    let rel = if let Some(after) = clean.strip_prefix("//") {
        let mut parts = after.splitn(3, '/');
        let _d = parts.next();
        let _s = parts.next();
        parts.next().unwrap_or("")
    } else {
        clean.trim_start_matches('/')
    };
    let segs: Vec<&str> = rel.split('/').filter(|s| !s.is_empty()).collect();
    if segs.len() <= 1 {
        "Root".to_string()
    } else if segs.len() == 2 {
        segs[0].to_string()
    } else {
        format!("{}/{}", segs[0], segs[1])
    }
}

pub(super) fn phase_sort_rank(key: &str) -> (u8, String) {
    let low = key.to_ascii_lowercase();
    let rank = if low == "root" {
        0
    } else if low.contains("/config") || low == "config" {
        1
    } else if low.contains("/build") || low == "build" {
        2
    } else if low.contains("/source") || low == "source" {
        3
    } else if low.contains("/shaders") || low == "shaders" {
        4
    } else if low.contains("/content") {
        6
    } else if low.contains("/binaries") {
        7
    } else {
        5
    };
    (rank, low)
}

pub fn plan_upload_phases(
    items: &[&UploadGuardItem],
    max_files: usize,
    max_bytes: u64,
) -> Vec<UploadBatch> {
    use std::collections::BTreeMap;

    let limit_files = max_files.max(1);
    let limit_bytes = max_bytes.max(1);
    let mut groups: BTreeMap<(u8, String), (String, Vec<&UploadGuardItem>)> = BTreeMap::new();
    for &it in items {
        let key = phase_group_key(&it.depot_path);
        let rank = phase_sort_rank(&key);
        groups.entry(rank).or_insert_with(|| (key, Vec::new())).1.push(it);
    }

    let mut phases: Vec<UploadBatch> = Vec::new();
    for (_rank, (label, group_items)) in groups {
        let mut group_batches: Vec<UploadBatch> = Vec::new();
        let mut cur_files: Vec<String> = Vec::new();
        let mut cur_bytes: u64 = 0;
        let mut add_c = 0usize;
        let mut edit_c = 0usize;
        let mut del_c = 0usize;
        let mut warn_c = 0usize;

        for it in group_items {
            let exceed_count = cur_files.len() >= limit_files;
            let exceed_bytes = !cur_files.is_empty() && cur_bytes.saturating_add(it.size_bytes) > limit_bytes;
            if exceed_count || exceed_bytes {
                group_batches.push(UploadBatch {
                    index: 0,
                    total: 0,
                    label: label.clone(),
                    files: std::mem::take(&mut cur_files),
                    total_bytes: cur_bytes,
                    add_count: add_c,
                    edit_count: edit_c,
                    delete_count: del_c,
                    warn_count: warn_c,
                });
                cur_bytes = 0;
                add_c = 0;
                edit_c = 0;
                del_c = 0;
                warn_c = 0;
            }
            let act_low = it.action.to_ascii_lowercase();
            if act_low.contains("add") || act_low == "+" {
                add_c += 1;
            } else if act_low.contains("delete") || act_low == "-" {
                del_c += 1;
            } else {
                edit_c += 1;
            }
            if it.level == UploadGuardLevel::WarnLarge {
                warn_c += 1;
            }
            cur_files.push(it.depot_path.clone());
            cur_bytes = cur_bytes.saturating_add(it.size_bytes);
        }
        if !cur_files.is_empty() {
            group_batches.push(UploadBatch {
                index: 0,
                total: 0,
                label: label.clone(),
                files: cur_files,
                total_bytes: cur_bytes,
                add_count: add_c,
                edit_count: edit_c,
                delete_count: del_c,
                warn_count: warn_c,
            });
        }
        let parts = group_batches.len();
        if parts > 1 {
            for (pi, b) in group_batches.iter_mut().enumerate() {
                b.label = format!("{label} ({}/{})", pi + 1, parts);
            }
        }
        phases.extend(group_batches);
    }

    let total = phases.len();
    for (i, b) in phases.iter_mut().enumerate() {
        b.index = i + 1;
        b.total = total;
    }
    phases
}

pub fn plan_upload_batches(
    items: &[&UploadGuardItem],
    max_files: usize,
    max_bytes: u64,
) -> Vec<UploadBatch> {
    let limit_files = max_files.max(1);
    let limit_bytes = max_bytes.max(1);
    let mut batches: Vec<UploadBatch> = Vec::new();
    let mut cur_files: Vec<String> = Vec::new();
    let mut cur_bytes: u64 = 0;

    for it in items {
        let would_exceed_count = cur_files.len() >= limit_files;
        let would_exceed_bytes = !cur_files.is_empty() && cur_bytes.saturating_add(it.size_bytes) > limit_bytes;
        if would_exceed_count || would_exceed_bytes {
            batches.push(UploadBatch {
                index: batches.len() + 1,
                total: 0,
                label: format!("Batch {}", batches.len() + 1),
                files: std::mem::take(&mut cur_files),
                total_bytes: cur_bytes,
                add_count: 0,
                edit_count: 0,
                delete_count: 0,
                warn_count: 0,
            });
            cur_bytes = 0;
        }
        cur_files.push(it.depot_path.clone());
        cur_bytes = cur_bytes.saturating_add(it.size_bytes);
    }

    if !cur_files.is_empty() {
        batches.push(UploadBatch {
            index: batches.len() + 1,
            total: 0,
            label: format!("Batch {}", batches.len() + 1),
            files: cur_files,
            total_bytes: cur_bytes,
            add_count: 0,
            edit_count: 0,
            delete_count: 0,
            warn_count: 0,
        });
    }

    let total = batches.len();
    for b in &mut batches {
        b.total = total;
    }
    batches
}

pub fn run_p4_streaming<F>(cfg: &P4Config, args: &[&str], mut on_line: F) -> Result<String, String>
where
    F: FnMut(bool, &str),
{
    use std::io::{BufRead, BufReader};
    use std::process::Stdio;
    use std::sync::mpsc;

    let mut cmd = Command::new("p4");
    if !cfg.port.trim().is_empty() {
        cmd.arg("-p").arg(cfg.port.trim());
    }
    if !cfg.user.trim().is_empty() {
        cmd.arg("-u").arg(cfg.user.trim());
    }
    if !cfg.client.trim().is_empty() {
        cmd.arg("-c").arg(cfg.client.trim());
    }
    if !cfg.workspace_dir.trim().is_empty() {
        cmd.current_dir(cfg.workspace_dir.trim());
    }
    cmd.args(args).stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(target_os = "windows")]
    cmd.creation_flags(0x0800_0000);

    let mut child = cmd.spawn().map_err(|e| format!("Failed to run p4: {e}"))?;
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let (tx, rx) = mpsc::channel::<(bool, String)>();

    let h_out = stdout.map(|s| {
        let tx_o = tx.clone();
        std::thread::spawn(move || {
            let reader = BufReader::new(s);
            for line in reader.lines().map_while(Result::ok) {
                let _ = tx_o.send((false, line));
            }
        })
    });
    let h_err = stderr.map(|s| {
        let tx_e = tx.clone();
        std::thread::spawn(move || {
            let reader = BufReader::new(s);
            for line in reader.lines().map_while(Result::ok) {
                let _ = tx_e.send((true, line));
            }
        })
    });
    drop(tx);

    let mut all_out = String::new();
    let mut all_err = String::new();
    for (is_err, line) in rx {
        on_line(is_err, &line);
        if is_err {
            if !all_err.is_empty() {
                all_err.push('\n');
            }
            all_err.push_str(&line);
        } else {
            if !all_out.is_empty() {
                all_out.push('\n');
            }
            all_out.push_str(&line);
        }
    }

    if let Some(h) = h_out {
        let _ = h.join();
    }
    if let Some(h) = h_err {
        let _ = h.join();
    }
    let status = child.wait().map_err(|e| format!("Failed waiting for p4: {e}"))?;
    if status.success() {
        Ok(all_out)
    } else if !all_err.is_empty() {
        Err(all_err)
    } else {
        Err(if all_out.is_empty() {
            format!("p4 exited with status {status}")
        } else {
            all_out
        })
    }
}

pub(super) fn write_p4_argfile(files: &[String], tag: &str) -> Result<std::path::PathBuf, String> {
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let path = std::env::temp_dir().join(format!("versioning_p4_{tag}_{ts}.txt"));
    let mut body = String::new();
    for f in files {
        let clean = f.split('#').next().unwrap_or(f).trim();
        if !clean.is_empty() {
            body.push_str(clean);
            body.push('\n');
        }
    }
    std::fs::write(&path, body.as_bytes()).map_err(|e| format!("Failed to write argfile: {e}"))?;
    Ok(path)
}

pub fn p4_submit_batched_streaming<FL, FP>(
    cfg: &P4Config,
    dev_mode: bool,
    description: &str,
    batches: &[UploadBatch],
    start_phase_idx: usize,
    use_parallel: bool,
    cancel: &std::sync::atomic::AtomicBool,
    mut on_log: FL,
    mut on_progress: FP,
) -> Result<String, (usize, String)>
where
    FL: FnMut(&str, String),
    FP: FnMut(usize, usize, usize, usize, u64, u64),
{
    use std::sync::atomic::Ordering;

    require_dev(dev_mode).map_err(|e| (start_phase_idx, e))?;
    let desc = description.trim();
    if desc.is_empty() {
        return Err((start_phase_idx, "Submit description cannot be empty.".into()));
    }
    if batches.is_empty() {
        return Err((start_phase_idx, "No phases to submit.".into()));
    }

    let total_batches = batches.len();
    let total_files: usize = batches.iter().map(|b| b.files.len()).sum();
    let total_bytes: u64 = batches.iter().map(|b| b.total_bytes).sum();
    let mut files_done: usize = batches.iter().take(start_phase_idx).map(|b| b.files.len()).sum();
    let mut bytes_done: u64 = batches.iter().take(start_phase_idx).map(|b| b.total_bytes).sum();
    on_progress(start_phase_idx, total_batches, files_done, total_files, bytes_done, total_bytes);

    let mut summary_lines = Vec::new();
    for (idx, b) in batches.iter().enumerate().skip(start_phase_idx) {
        if cancel.load(Ordering::Relaxed) {
            on_log(
                "WARN",
                format!("Upload cancelled before Phase {}/{} ({})", b.index, b.total, b.label),
            );
            return Err((idx, "Cancelled by user".into()));
        }
        let batch_desc = if total_batches > 1 {
            format!("{desc} [Phase {}/{}: {}]", b.index, b.total, b.label)
        } else {
            desc.to_string()
        };
        on_log(
            "INFO",
            format!(
                "Creating changelist for Phase {}/{} — {} ({} files, {})...",
                b.index,
                b.total,
                b.label,
                b.files.len(),
                format_size_bytes(b.total_bytes)
            ),
        );
        let out = p4_new_changelist(cfg, dev_mode, &batch_desc).map_err(|e| (idx, e))?;
        let cl_num = out
            .split_whitespace()
            .nth(1)
            .filter(|s| s.chars().all(|c| c.is_ascii_digit()))
            .ok_or_else(|| (idx, format!("Could not parse created CL from: {out}")))?
            .to_string();
        on_log("OK", format!("Changelist #{cl_num} ready for Phase {}/{}", b.index, b.total));

        let argfile = write_p4_argfile(&b.files, &format!("p{}", b.index)).map_err(|e| (idx, e))?;
        let argfile_s = argfile.to_string_lossy().to_string();

        // Auto-reconcile any unstaged files in this phase via `p4 -x <list> reconcile`
        on_log("CMD", format!("p4 -x <list> reconcile -c {cl_num} ({} files)", b.files.len()));
        let _ = run_p4_streaming(cfg, &["-x", &argfile_s, "reconcile", "-c", cl_num.as_str()], |is_err, line| {
            on_log(if is_err { "WARN" } else { "INFO" }, line.to_string());
        });

        on_log("CMD", format!("p4 -x <list> reopen -c {cl_num} ({} files)", b.files.len()));
        let reopen_res = run_p4_streaming(cfg, &["-x", &argfile_s, "reopen", "-c", cl_num.as_str()], |is_err, line| {
            on_log(if is_err { "ERR" } else { "INFO" }, line.to_string());
        });
        let _ = std::fs::remove_file(&argfile);
        if let Err(e) = reopen_res {
            on_log("ERR", format!("Reopen failed for Phase {}/{} (CL #{cl_num}): {e}", b.index, b.total));
            return Err((idx, format!("Phase {}/{} reopen failed: {e}", b.index, b.total)));
        }

        let submit_res = if use_parallel {
            on_log("CMD", format!("p4 submit --parallel=threads=4 -c {cl_num}"));
            match run_p4_streaming(
                cfg,
                &["submit", "--parallel=threads=4", "-c", cl_num.as_str()],
                |is_err, line| on_log(if is_err { "ERR" } else { "INFO" }, line.to_string()),
            ) {
                Ok(v) => Ok(v),
                Err(e) if e.to_ascii_lowercase().contains("parallel") || e.to_ascii_lowercase().contains("invalid option") => {
                    on_log("WARN", "Server rejected --parallel flag; retrying standard submit...".to_string());
                    run_p4_streaming(cfg, &["submit", "-c", cl_num.as_str()], |is_err, line| {
                        on_log(if is_err { "ERR" } else { "INFO" }, line.to_string());
                    })
                }
                Err(e) => Err(e),
            }
        } else {
            on_log("CMD", format!("p4 submit -c {cl_num}"));
            run_p4_streaming(cfg, &["submit", "-c", cl_num.as_str()], |is_err, line| {
                on_log(if is_err { "ERR" } else { "INFO" }, line.to_string());
            })
        };

        match submit_res {
            Ok(_) => {
                files_done += b.files.len();
                bytes_done = bytes_done.saturating_add(b.total_bytes);
                on_progress(b.index, b.total, files_done, total_files, bytes_done, total_bytes);
                let msg = format!("Phase {}/{} complete — {} (CL #{cl_num})", b.index, b.total, b.label);
                on_log("OK", msg.clone());
                summary_lines.push(msg);
            }
            Err(e) => {
                on_log("ERR", format!("Phase {}/{} failed (CL #{cl_num}): {e}", b.index, b.total));
                return Err((idx, format!("Phase {}/{} failed: {e}", b.index, b.total)));
            }
        }
    }

    Ok(summary_lines.join(" | "))
}

pub fn p4_shelve_batched_streaming<FL, FP>(
    cfg: &P4Config,
    dev_mode: bool,
    description: &str,
    batches: &[UploadBatch],
    start_phase_idx: usize,
    use_parallel: bool,
    cancel: &std::sync::atomic::AtomicBool,
    mut on_log: FL,
    mut on_progress: FP,
) -> Result<Vec<String>, (usize, Vec<String>, String)>
where
    FL: FnMut(&str, String),
    FP: FnMut(usize, usize, usize, usize, u64, u64, Option<String>),
{
    use std::sync::atomic::Ordering;

    require_dev(dev_mode).map_err(|e| (start_phase_idx, Vec::new(), e))?;
    let desc = description.trim();
    if desc.is_empty() {
        return Err((start_phase_idx, Vec::new(), "Description cannot be empty.".into()));
    }
    if batches.is_empty() {
        return Err((start_phase_idx, Vec::new(), "No phases to shelve.".into()));
    }

    let total_batches = batches.len();
    let total_files: usize = batches.iter().map(|b| b.files.len()).sum();
    let total_bytes: u64 = batches.iter().map(|b| b.total_bytes).sum();
    let mut files_done: usize = batches.iter().take(start_phase_idx).map(|b| b.files.len()).sum();
    let mut bytes_done: u64 = batches.iter().take(start_phase_idx).map(|b| b.total_bytes).sum();
    let mut shelved_cls: Vec<String> = Vec::new();
    on_progress(start_phase_idx, total_batches, files_done, total_files, bytes_done, total_bytes, None);

    for (idx, b) in batches.iter().enumerate().skip(start_phase_idx) {
        if cancel.load(Ordering::Relaxed) {
            on_log(
                "WARN",
                format!("Shelve cancelled before Phase {}/{} ({})", b.index, b.total, b.label),
            );
            return Err((idx, shelved_cls, "Cancelled by user".into()));
        }
        let batch_desc = if total_batches > 1 {
            format!("[DRAFT SHELF] {desc} [Phase {}/{}: {}]", b.index, b.total, b.label)
        } else {
            format!("[DRAFT SHELF] {desc}")
        };
        on_log(
            "INFO",
            format!(
                "Creating draft changelist for Phase {}/{} — {} ({} files, {})...",
                b.index,
                b.total,
                b.label,
                b.files.len(),
                format_size_bytes(b.total_bytes)
            ),
        );
        let out = p4_new_changelist(cfg, dev_mode, &batch_desc)
            .map_err(|e| (idx, shelved_cls.clone(), e))?;
        let cl_num = out
            .split_whitespace()
            .nth(1)
            .filter(|s| s.chars().all(|c| c.is_ascii_digit()))
            .ok_or_else(|| (idx, shelved_cls.clone(), format!("Could not parse CL from: {out}")))?
            .to_string();

        let argfile = write_p4_argfile(&b.files, &format!("sh{}", b.index))
            .map_err(|e| (idx, shelved_cls.clone(), e))?;
        let argfile_s = argfile.to_string_lossy().to_string();

        on_log("CMD", format!("p4 -x <list> reconcile -c {cl_num} ({} files)", b.files.len()));
        let _ = run_p4_streaming(cfg, &["-x", &argfile_s, "reconcile", "-c", cl_num.as_str()], |is_err, line| {
            on_log(if is_err { "WARN" } else { "INFO" }, line.to_string());
        });

        on_log("CMD", format!("p4 -x <list> reopen -c {cl_num} ({} files)", b.files.len()));
        let reopen_res = run_p4_streaming(cfg, &["-x", &argfile_s, "reopen", "-c", cl_num.as_str()], |is_err, line| {
            on_log(if is_err { "ERR" } else { "INFO" }, line.to_string());
        });
        let _ = std::fs::remove_file(&argfile);
        if let Err(e) = reopen_res {
            on_log("ERR", format!("Reopen failed for Phase {}/{} (CL #{cl_num}): {e}", b.index, b.total));
            return Err((idx, shelved_cls, format!("Phase {}/{} reopen failed: {e}", b.index, b.total)));
        }

        let shelve_res = if use_parallel {
            on_log("CMD", format!("p4 shelve --parallel=threads=4 -c {cl_num}"));
            match run_p4_streaming(
                cfg,
                &["shelve", "--parallel=threads=4", "-c", cl_num.as_str()],
                |is_err, line| on_log(if is_err { "ERR" } else { "INFO" }, line.to_string()),
            ) {
                Ok(v) => Ok(v),
                Err(e) if e.to_ascii_lowercase().contains("parallel") || e.to_ascii_lowercase().contains("invalid option") => {
                    on_log("WARN", "Server rejected --parallel flag; retrying standard shelve...".to_string());
                    run_p4_streaming(cfg, &["shelve", "-c", cl_num.as_str()], |is_err, line| {
                        on_log(if is_err { "ERR" } else { "INFO" }, line.to_string());
                    })
                }
                Err(e) => Err(e),
            }
        } else {
            on_log("CMD", format!("p4 shelve -c {cl_num}"));
            run_p4_streaming(cfg, &["shelve", "-c", cl_num.as_str()], |is_err, line| {
                on_log(if is_err { "ERR" } else { "INFO" }, line.to_string());
            })
        };

        match shelve_res {
            Ok(_) => {
                files_done += b.files.len();
                bytes_done = bytes_done.saturating_add(b.total_bytes);
                shelved_cls.push(cl_num.clone());
                on_progress(
                    b.index,
                    b.total,
                    files_done,
                    total_files,
                    bytes_done,
                    total_bytes,
                    Some(cl_num.clone()),
                );
                on_log("OK", format!("Shelved Phase {}/{} as CL #{cl_num}", b.index, b.total));
            }
            Err(e) => {
                on_log("ERR", format!("Shelve Phase {}/{} failed (CL #{cl_num}): {e}", b.index, b.total));
                return Err((idx, shelved_cls, format!("Phase {}/{} shelve failed: {e}", b.index, b.total)));
            }
        }
    }

    Ok(shelved_cls)
}

pub fn p4_submit_shelved_cls<FL>(
    cfg: &P4Config,
    dev_mode: bool,
    cls: &[String],
    cancel: &std::sync::atomic::AtomicBool,
    mut on_log: FL,
) -> Result<String, (usize, String)>
where
    FL: FnMut(&str, String),
{
    use std::sync::atomic::Ordering;

    require_dev(dev_mode).map_err(|e| (0, e))?;
    if cls.is_empty() {
        return Err((0, "No shelved changelists to publish.".into()));
    }
    let mut done = Vec::new();
    for (idx, cl) in cls.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            on_log("WARN", format!("Publish cancelled before CL #{cl}"));
            return Err((idx, "Cancelled by user".into()));
        }
        on_log("CMD", format!("p4 submit -e {cl}"));
        match run_p4_streaming(cfg, &["submit", "-e", cl.as_str()], |is_err, line| {
            on_log(if is_err { "ERR" } else { "INFO" }, line.to_string());
        }) {
            Ok(_) => {
                let m = format!("Published shelved CL #{cl}");
                on_log("OK", m.clone());
                done.push(m);
            }
            Err(e) => {
                on_log("ERR", format!("Failed to publish CL #{cl}: {e}"));
                return Err((idx, format!("CL #{cl} failed: {e}")));
            }
        }
    }
    Ok(done.join(" | "))
}
