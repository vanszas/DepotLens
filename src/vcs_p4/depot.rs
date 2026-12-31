use super::*;

#[derive(Debug, Clone, Default)]

pub struct P4FileMeta {
    pub depot_path: String,
    pub head_rev: usize,
    pub have_rev: usize,
    pub head_action: String,
    pub head_change: String,
    pub head_user: String,
    pub head_date: String,
    pub action: String,
    pub other_open: Vec<String>,
    pub other_lock: Vec<String>,
}

#[derive(Debug, Clone, Default)]
pub struct P4FileLogEntry {
    pub rev: usize,
    pub change: String,
    pub action: String,
    pub date: String,
    pub user_client: String,
    pub description: String,
}

#[derive(Debug, Clone, Default)]
pub struct P4TeamOpened {
    pub depot_path: String,
    pub rev: String,
    pub action: String,
    pub change: String,
    pub user_client: String,
    pub locked: bool,
}

#[derive(Debug, Clone, Default)]
pub struct P4StreamClient {
    pub client: String,
    pub owner: String,
    pub updated: String,
    pub host: String,
    pub root: String,
}

#[derive(Debug, Clone, Default)]
pub struct P4DepotEntry {
    pub name: String,
    pub depot_path: String,
    pub is_dir: bool,
    pub rev: String,
    pub have_rev: String,
    pub file_type: String,
    pub action: String,
}

#[derive(Debug, Clone, Default)]
pub struct P4DepotNodeActivity {
    pub path: String,
    pub is_dir: bool,
    pub active_users: Vec<P4TeamOpened>,
    pub recent_updates: Vec<P4Changelist>,
    pub stream_clients: Vec<P4StreamClient>,
}

#[derive(Debug, Clone, Default)]
pub struct P4AnnotateLine {
    pub change: String,
    pub user: String,
    pub line_no: usize,
    pub text: String,
}

pub(super) fn require_dev(dev_mode: bool) -> Result<(), String> {
    if !dev_mode {
        return Err("Blocked: Read-Only mode is active. Switch to DEV mode first.".into());
    }
    Ok(())
}

pub fn parse_fstat(text: &str) -> P4FileMeta {
    let mut meta = P4FileMeta::default();
    for line in text.lines() {
        let Some(rest) = line.strip_prefix("... ") else {
            continue;
        };
        let rest = rest.trim();
        let Some((key, val)) = rest.split_once(' ') else {
            continue;
        };
        let val = val.trim();
        match key {
            "depotFile" => meta.depot_path = val.to_string(),
            "headRev" => meta.head_rev = val.parse().unwrap_or(0),
            "haveRev" => meta.have_rev = val.parse().unwrap_or(0),
            "headAction" => meta.head_action = val.to_string(),
            "headChange" => meta.head_change = val.to_string(),
            "action" => meta.action = val.to_string(),
            k if k.starts_with("otherOpen") && k != "otherOpen" => {
                meta.other_open.push(val.to_string());
            }
            k if k.starts_with("otherLock") && k != "otherLock" => {
                meta.other_lock.push(val.to_string());
            }
            _ => {}
        }
    }
    meta
}

pub fn parse_filelog(text: &str) -> Vec<P4FileLogEntry> {
    let mut out = Vec::new();
    let mut cur: Option<P4FileLogEntry> = None;
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("... #") {
            if let Some(entry) = cur.take() {
                out.push(entry);
            }
            let tokens: Vec<&str> = rest.split_whitespace().collect();
            let rev = tokens.first().and_then(|s| s.parse().ok()).unwrap_or(0);
            let change = tokens
                .iter()
                .position(|&t| t == "change")
                .and_then(|i| tokens.get(i + 1))
                .copied()
                .unwrap_or("")
                .to_string();
            let action = tokens
                .iter()
                .position(|&t| t == "change")
                .and_then(|i| tokens.get(i + 2))
                .copied()
                .unwrap_or("")
                .to_string();
            let date = tokens
                .iter()
                .position(|&t| t == "on")
                .and_then(|i| tokens.get(i + 1))
                .copied()
                .unwrap_or("")
                .to_string();
            let user_client = tokens
                .iter()
                .position(|&t| t == "by")
                .and_then(|i| tokens.get(i + 1))
                .copied()
                .unwrap_or("")
                .to_string();
            cur = Some(P4FileLogEntry {
                rev,
                change,
                action,
                date,
                user_client,
                description: String::new(),
            });
        } else if let Some(ref mut entry) = cur {
            let trimmed = line.trim();
            if !trimmed.is_empty() && !trimmed.starts_with("... ") {
                if !entry.description.is_empty() {
                    entry.description.push(' ');
                }
                entry.description.push_str(trimmed);
            }
        }
    }
    if let Some(entry) = cur {
        out.push(entry);
    }
    out
}

pub fn parse_opened_all(text: &str) -> Vec<P4TeamOpened> {
    let mut out = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.contains("File(s) not opened") {
            continue;
        }
        let (path_rev, rest) = trimmed.split_once(" - ").unwrap_or((trimmed, ""));
        let (depot_path, rev) = path_rev.rsplit_once('#').unwrap_or((path_rev, ""));
        let locked = rest.contains("*locked*");
        let action = rest.split_whitespace().next().unwrap_or("").to_string();
        let change = rest
            .split_whitespace()
            .skip(1)
            .take(2)
            .collect::<Vec<_>>()
            .join(" ");
        let user_client = rest
            .split(" by ")
            .nth(1)
            .map(|s| s.split_whitespace().next().unwrap_or("").to_string())
            .unwrap_or_default();
        out.push(P4TeamOpened {
            depot_path: depot_path.trim().to_string(),
            rev: rev.trim().to_string(),
            action,
            change,
            user_client,
            locked,
        });
    }
    out
}

pub fn parse_stream_clients(text: &str) -> Vec<P4StreamClient> {
    let mut out = Vec::new();
    for line in text.lines() {
        let t = line.trim();
        if !t.starts_with("Client ") {
            continue;
        }
        let parts: Vec<&str> = t.split_whitespace().collect();
        let client = parts.get(1).copied().unwrap_or("").to_string();
        let updated = parts.get(2).copied().unwrap_or("").to_string();
        let root = parts.get(4).copied().unwrap_or("").to_string();
        let (owner, host) = if let Some(idx) = t.find(" '") {
            let _ = idx;
            (String::new(), String::new())
        } else {
            (String::new(), String::new())
        };
        out.push(P4StreamClient {
            client,
            owner,
            updated,
            host,
            root,
        });
    }
    out
}

pub fn list_depot_entries(cfg: &P4Config, depot_prefix: &str) -> Result<Vec<P4DepotEntry>, String> {
    let p = depot_prefix.trim().trim_end_matches('/');
    if p.is_empty() || p == "/" || p == "//" {
        let mut entries = Vec::new();
        let mut seen = std::collections::HashSet::new();
        if let Ok(out) = run_p4(cfg, &["depots"]) {
            for line in out.lines() {
                if let Some(rest) = line.strip_prefix("Depot ") {
                    let name = rest.split_whitespace().next().unwrap_or("").trim();
                    if !name.is_empty() && seen.insert(name.to_string()) {
                        entries.push(P4DepotEntry {
                            name: name.to_string(),
                            depot_path: format!("//{name}"),
                            is_dir: true,
                            rev: String::new(),
                            have_rev: String::new(),
                            file_type: String::new(),
                            action: String::new(),
                        });
                    }
                }
            }
        }
        if entries.is_empty() {
            if let Ok(out) = run_p4(cfg, &["streams", "-m", "60"]) {
                for line in out.lines() {
                    if let Some(rest) = line.strip_prefix("Stream ") {
                        let st = rest.split_whitespace().next().unwrap_or("").trim();
                        if let Some(depot) = st.strip_prefix("//").and_then(|r| r.split('/').next()) {
                            if !depot.is_empty() && seen.insert(depot.to_string()) {
                                entries.push(P4DepotEntry {
                                    name: depot.to_string(),
                                    depot_path: format!("//{depot}"),
                                    is_dir: true,
                                    rev: String::new(),
                                    have_rev: String::new(),
                                    file_type: String::new(),
                                    action: String::new(),
                                });
                            }
                        }
                    }
                }
            }
        }
        return Ok(entries);
    }

    let depth = p
        .strip_prefix("//")
        .map(|r| r.split('/').filter(|s| !s.is_empty()).count())
        .unwrap_or(0);
    let wildcard = format!("{p}/*");
    let (dirs_res, files_res, have_res) = std::thread::scope(|s| {
        let h1 = s.spawn(|| run_p4(cfg, &["dirs", &wildcard]));
        let h2 = s.spawn(|| {
            if depth <= 1 {
                Err(String::new())
            } else {
                run_p4(cfg, &["files", "-e", &wildcard])
            }
        });
        let h3 = s.spawn(|| {
            if depth < 2 {
                Err(String::new())
            } else {
                run_p4(cfg, &["have", &wildcard])
            }
        });
        (
            h1.join().unwrap_or(Err(String::new())),
            h2.join().unwrap_or(Err(String::new())),
            h3.join().unwrap_or(Err(String::new())),
        )
    });

    let mut have_map: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    if let Ok(have_out) = have_res {
        for line in have_out.lines() {
            let t = line.trim();
            if let Some((lhs, _)) = t.split_once(" - ") {
                if let Some((dp, rev)) = lhs.rsplit_once('#') {
                    have_map.insert(dp.trim().to_string(), rev.trim().to_string());
                }
            }
        }
    }

    let mut entries = Vec::new();
    if let Ok(dirs_out) = dirs_res {
        for line in dirs_out.lines() {
            let t = line.trim();
            if t.is_empty() || t.contains("no such file") {
                continue;
            }
            let name = t.rsplit('/').next().unwrap_or(t).to_string();
            entries.push(P4DepotEntry {
                name,
                depot_path: t.to_string(),
                is_dir: true,
                rev: String::new(),
                have_rev: String::new(),
                file_type: String::new(),
                action: String::new(),
            });
        }
    }
    if let Ok(files_out) = files_res {
        for line in files_out.lines() {
            let t = line.trim();
            if t.is_empty() || t.contains("no such file") {
                continue;
            }
            let (path_rev, rest) = t.split_once(" - ").unwrap_or((t, ""));
            let action = rest.split_whitespace().next().unwrap_or("").to_string();
            if action.contains("delete") {
                continue;
            }
            let file_type = rest
                .split('(')
                .nth(1)
                .and_then(|s| s.split(')').next())
                .unwrap_or("")
                .trim()
                .to_string();
            let (dp, rev) = path_rev.rsplit_once('#').unwrap_or((path_rev, ""));
            let have_rev = have_map.get(dp).cloned().unwrap_or_default();
            let name = dp.rsplit('/').next().unwrap_or(dp).to_string();
            entries.push(P4DepotEntry {
                name,
                depot_path: dp.to_string(),
                is_dir: false,
                rev: rev.to_string(),
                have_rev,
                file_type,
                action,
            });
        }
    }
    entries.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()))
    });
    Ok(entries)
}

pub fn read_file_meta(cfg: &P4Config, path: &str) -> Result<P4FileMeta, String> {
    let clean = path.split('#').next().unwrap_or(path);
    let out = run_p4(cfg, &["fstat", "-Oa", clean])?;
    let mut meta = parse_fstat(&out);
    if meta.depot_path.is_empty() {
        meta.depot_path = clean.to_string();
    }
    Ok(meta)
}

pub fn read_file_history(cfg: &P4Config, path: &str, max: usize) -> Result<Vec<P4FileLogEntry>, String> {
    let clean = path.split('#').next().unwrap_or(path);
    let max_s = max.to_string();
    let out = run_p4(cfg, &["filelog", "-l", "-m", &max_s, clean])?;
    Ok(parse_filelog(&out))
}

pub fn read_file_annotate(cfg: &P4Config, path: &str) -> Result<Vec<P4AnnotateLine>, String> {
    let clean = path.split('#').next().unwrap_or(path);
    let out = run_p4(cfg, &["annotate", "-u", "-c", "-q", clean])?;
    let mut lines = Vec::new();
    for (idx, line) in out.lines().take(4_000).enumerate() {
        let (meta_part, text_part) = if let Some((cl, rest)) = line.split_once(':') {
            if let Some((u, body)) = rest.trim_start().split_once(' ') {
                let text = body
                    .trim_start()
                    .split_once(' ')
                    .map(|(_, t)| t)
                    .unwrap_or(body);
                ((cl.trim().to_string(), u.trim().to_string()), text.to_string())
            } else {
                ((cl.trim().to_string(), String::new()), rest.to_string())
            }
        } else {
            ((String::new(), String::new()), line.to_string())
        };
        lines.push(P4AnnotateLine {
            change: meta_part.0,
            user: meta_part.1,
            line_no: idx + 1,
            text: text_part,
        });
    }
    Ok(lines)
}

pub fn read_team_activity(
    cfg: &P4Config,
    stream_or_prefix: &str,
) -> (Vec<P4TeamOpened>, Vec<P4StreamClient>, Option<String>) {
    let scope = workspace_depot_scope(cfg, Some(stream_or_prefix));
    let stream_arg = stream_or_prefix.trim().trim_end_matches('/').to_string();
    let has_stream = stream_arg.starts_with("//") && stream_arg.matches('/').count() >= 3;

    let (opened_res, clients_res) = std::thread::scope(|s| {
        let h1 = s.spawn(|| run_p4(cfg, &["opened", "-a", "-m", "500", &scope]));
        let h2 = s.spawn(|| {
            if has_stream {
                run_p4(cfg, &["clients", "-S", &stream_arg])
            } else {
                Ok(String::new())
            }
        });
        (
            h1.join().unwrap_or(Err(String::new())),
            h2.join().unwrap_or(Err(String::new())),
        )
    });

    let mut err = None;
    let opened = match opened_res {
        Ok(out) => parse_opened_all(&out),
        Err(e) => {
            if !e.is_empty() {
                err = Some(e);
            }
            Vec::new()
        }
    };
    let clients = clients_res
        .ok()
        .map(|o| parse_stream_clients(&o))
        .unwrap_or_default();
    (opened, clients, err)
}

pub fn preview_sync(cfg: &P4Config, scope: &str) -> Result<Vec<String>, String> {
    let target = if scope.trim().is_empty() { "..." } else { scope.trim() };
    let out = run_p4(cfg, &["sync", "-n", target])?;
    Ok(out
        .lines()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
        .collect())
}

pub fn preview_reconcile(cfg: &P4Config, scope: &str) -> Result<Vec<String>, String> {
    let target = if scope.trim().is_empty() { "..." } else { scope.trim() };
    let out = run_p4(cfg, &["reconcile", "-n", target])?;
    Ok(out
        .lines()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
        .collect())
}

// ---------------------------------------------------------------------------
// DEV-Mode Write Operations (strictly blocked when dev_mode == false)
// ---------------------------------------------------------------------------

pub fn p4_edit(cfg: &P4Config, dev_mode: bool, path: &str) -> Result<String, String> {
    require_dev(dev_mode)?;
    run_p4(cfg, &["edit", path.split('#').next().unwrap_or(path)])
}

pub fn p4_add(cfg: &P4Config, dev_mode: bool, path: &str) -> Result<String, String> {
    require_dev(dev_mode)?;
    run_p4(cfg, &["add", path.split('#').next().unwrap_or(path)])
}

pub fn p4_delete(cfg: &P4Config, dev_mode: bool, path: &str) -> Result<String, String> {
    require_dev(dev_mode)?;
    run_p4(cfg, &["delete", path.split('#').next().unwrap_or(path)])
}

pub fn p4_revert(
    cfg: &P4Config,
    dev_mode: bool,
    path: &str,
    unchanged_only: bool,
) -> Result<String, String> {
    require_dev(dev_mode)?;
    let target = if path.trim().is_empty() {
        "..."
    } else {
        path.split('#').next().unwrap_or(path)
    };
    if unchanged_only {
        run_p4(cfg, &["revert", "-a", target])
    } else {
        run_p4(cfg, &["revert", target])
    }
}

pub fn p4_sync(cfg: &P4Config, dev_mode: bool, scope: &str) -> Result<String, String> {
    require_dev(dev_mode)?;
    let target = if scope.trim().is_empty() { "..." } else { scope.trim() };
    run_p4(cfg, &["sync", target])
}

pub fn p4_sync_force(
    cfg: &P4Config,
    dev_mode: bool,
    scope: &str,
    force: bool,
) -> Result<String, String> {
    require_dev(dev_mode)?;
    let target = if scope.trim().is_empty() { "..." } else { scope.trim() };
    if force {
        run_p4(cfg, &["sync", "-f", target])
    } else {
        run_p4(cfg, &["sync", target])
    }
}

pub fn p4_switch_stream(
    cfg: &P4Config,
    dev_mode: bool,
    stream: &str,
) -> Result<String, String> {
    require_dev(dev_mode)?;
    let s = stream.trim().trim_end_matches('/');
    let rest = s.strip_prefix("//").unwrap_or("");
    if !s.starts_with("//") || rest.split('/').filter(|p| !p.is_empty()).count() < 2 {
        return Err("Invalid stream path. Expected //Depot/Stream.".into());
    }
    run_p4(cfg, &["client", "-s", "-S", s])
}

pub fn read_depot_node_activity(
    cfg: &P4Config,
    depot_path: &str,
    is_dir: bool,
) -> P4DepotNodeActivity {
    let p = depot_path.trim().trim_end_matches('/');
    let is_root = p.is_empty() || p == "/" || p == "//";
    let scope = if is_root {
        "//...".to_string()
    } else if is_dir {
        format!("{p}/...")
    } else {
        p.to_string()
    };
    let depth = p
        .strip_prefix("//")
        .map(|r| r.split('/').filter(|s| !s.is_empty()).count())
        .unwrap_or(0);
    let is_stream = is_dir && depth == 2;

    let (opened_res, changes_res, clients_res) = std::thread::scope(|s| {
        let h1 = s.spawn(|| {
            if is_root || depth < 2 {
                Err(String::new())
            } else {
                run_p4(cfg, &["opened", "-a", "-m", "60", &scope])
            }
        });
        let h2 = s.spawn(|| run_p4(cfg, &["changes", "-m", "8", "-s", "submitted", &scope]));
        let h3 = s.spawn(|| {
            if is_stream {
                run_p4(cfg, &["clients", "-S", p])
            } else {
                Err(String::new())
            }
        });
        (
            h1.join().unwrap_or(Err(String::new())),
            h2.join().unwrap_or(Err(String::new())),
            h3.join().unwrap_or(Err(String::new())),
        )
    });

    let active_users = opened_res.map(|s| parse_opened_all(&s)).unwrap_or_default();
    let stream_clients = clients_res
        .map(|s| parse_stream_clients(&s))
        .unwrap_or_default();
    let mut recent_updates = Vec::new();
    if let Ok(ch_out) = changes_res {
        for line in ch_out.lines() {
            let t = line.trim();
            if !t.starts_with("Change ") {
                continue;
            }
            let mut parts = t.split_whitespace();
            let _ = parts.next(); // "Change"
            let number = parts.next().unwrap_or("").to_string();
            let _ = parts.next(); // "on"
            let date = parts.next().unwrap_or("").to_string();
            let _ = parts.next(); // "by"
            let user_client = parts.next().unwrap_or("").to_string();
            let user = user_client.split('@').next().unwrap_or(&user_client).to_string();
            let desc = t
                .split('\'')
                .nth(1)
                .unwrap_or("")
                .trim()
                .to_string();
            recent_updates.push(P4Changelist {
                number,
                date,
                user_client,
                status: "submitted".to_string(),
                description: desc,
            });
        }
    }

    P4DepotNodeActivity {
        path: if is_root { "//".to_string() } else { p.to_string() },
        is_dir,
        active_users,
        recent_updates,
        stream_clients,
    }
}

pub fn p4_reconcile(cfg: &P4Config, dev_mode: bool, scope: &str) -> Result<String, String> {
    require_dev(dev_mode)?;
    let target = if scope.trim().is_empty() { "..." } else { scope.trim() };
    run_p4(cfg, &["reconcile", target])
}

pub fn p4_shelve(cfg: &P4Config, dev_mode: bool) -> Result<String, String> {
    require_dev(dev_mode)?;
    run_p4(cfg, &["shelve"])
}

pub fn p4_shelve_cl(cfg: &P4Config, dev_mode: bool, cl: &str) -> Result<String, String> {
    require_dev(dev_mode)?;
    let target_cl = cl.trim();
    if target_cl.is_empty() || target_cl.eq_ignore_ascii_case("default") {
        return Err("Create a numbered changelist before shelving.".into());
    }
    run_p4(cfg, &["shelve", "-c", target_cl])
}

pub fn p4_delete_cl(cfg: &P4Config, dev_mode: bool, cl: &str) -> Result<String, String> {
    require_dev(dev_mode)?;
    let target_cl = cl.trim();
    if target_cl.is_empty() || target_cl.eq_ignore_ascii_case("default") {
        return Err("Cannot delete the default changelist.".into());
    }
    run_p4(cfg, &["change", "-d", target_cl])
}

pub fn preview_resolve(cfg: &P4Config, scope: &str) -> Result<Vec<String>, String> {
    let target = if scope.trim().is_empty() { "..." } else { scope.trim() };
    let out = run_p4(cfg, &["resolve", "-n", target])?;
    Ok(out
        .lines()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty() && !l.contains("No file(s) to resolve"))
        .collect())
}

pub fn p4_reopen(cfg: &P4Config, dev_mode: bool, cl: &str, path: &str) -> Result<String, String> {
    require_dev(dev_mode)?;
    let target_cl = if cl.trim().is_empty() { "default" } else { cl.trim() };
    run_p4(cfg, &["reopen", "-c", target_cl, path.split('#').next().unwrap_or(path)])
}

pub fn p4_new_changelist(cfg: &P4Config, dev_mode: bool, description: &str) -> Result<String, String> {
    use std::io::Write;
    use std::process::Stdio;
    require_dev(dev_mode)?;
    let desc = description.trim();
    if desc.is_empty() {
        return Err("Changelist description cannot be empty.".into());
    }
    let mut cmd = Command::new("p4");
    if !cfg.workspace_dir.trim().is_empty() {
        let p = Path::new(cfg.workspace_dir.trim());
        if p.is_dir() {
            cmd.current_dir(p);
        }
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
    cmd.args(["change", "-i"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    let mut child = cmd.spawn().map_err(|e| format!("Failed to start p4 change -i: {e}"))?;
    let spec = format!(
        "Change: new\nDescription:\n\t{}\n",
        desc.replace('\n', "\n\t")
    );
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(spec.as_bytes());
    }
    let out = child.wait_with_output().map_err(|e| format!("p4 change -i failed: {e}"))?;
    let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
    if out.status.success() {
        Ok(stdout)
    } else {
        Err(if !stderr.is_empty() { stderr } else { stdout })
    }
}

pub fn p4_unshelve(cfg: &P4Config, dev_mode: bool, cl: &str) -> Result<String, String> {
    require_dev(dev_mode)?;
    let num = cl.trim();
    if num.is_empty() {
        return Err("Changelist number is required.".into());
    }
    run_p4(cfg, &["unshelve", "-s", num])
}

pub fn p4_resolve(
    cfg: &P4Config,
    dev_mode: bool,
    flag: &str,
    scope: &str,
) -> Result<String, String> {
    require_dev(dev_mode)?;
    let allowed = match flag {
        "-am" | "-at" | "-ay" => flag,
        _ => return Err(format!("Unsupported resolve flag: {flag}")),
    };
    let target = if scope.trim().is_empty() { "..." } else { scope.trim() };
    run_p4(cfg, &["resolve", allowed, target])
}

pub fn p4_print_file(cfg: &P4Config, path: &str) -> Result<String, String> {
    let clean = path.split('#').next().unwrap_or(path).trim();
    run_p4(cfg, &["print", "-q", clean])
}

pub fn p4_submit(
    cfg: &P4Config,
    dev_mode: bool,
    description: &str,
    files: &[String],
) -> Result<String, String> {
    require_dev(dev_mode)?;
    if description.trim().is_empty() {
        return Err("Submit description cannot be empty.".into());
    }
    let mut args = vec!["submit", "-d", description.trim()];
    for f in files {
        args.push(f.split('#').next().unwrap_or(f));
    }
    run_p4(cfg, &args)
}
