use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, Default)]
pub struct P4Config {
    pub workspace_dir: String,
    pub port: String,
    pub user: String,
    pub client: String,
}

#[derive(Debug, Clone)]
pub struct P4OpenedFile {
    pub depot_path: String,
    pub action: String,
    pub change: String,
    pub file_type: String,
}

#[derive(Debug, Clone)]
pub struct P4Changelist {
    pub number: String,
    pub date: String,
    pub user_client: String,
    pub status: String,
    pub description: String,
}

#[derive(Debug, Clone, Default)]
pub struct P4Snapshot {
    pub info: BTreeMap<String, String>,
    pub opened: Vec<P4OpenedFile>,
    pub changes: Vec<P4Changelist>,
    pub pending_changes: Vec<P4Changelist>,
    pub status_lines: Vec<String>,
    pub p4_available: bool,
    pub error: Option<String>,
}

pub(super) fn run_p4(cfg: &P4Config, args: &[&str]) -> Result<String, String> {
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
    cmd.args(args);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let out = cmd
        .output()
        .map_err(|e| format!("Failed to execute p4.exe: {e}"))?;

    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).to_string())
    } else {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
        Err(if !stderr.is_empty() { stderr } else { stdout })
    }
}

/// Return the depot scope strictly limited to the active workspace's stream or client view.
pub(super) fn workspace_depot_scope(cfg: &P4Config, stream: Option<&str>) -> String {
    if let Some(s) = stream.map(str::trim).filter(|s| !s.is_empty() && s.starts_with("//")) {
        return format!("{}/...", s.trim_end_matches('/'));
    }
    if !cfg.client.trim().is_empty() {
        return format!("//{}/...", cfg.client.trim());
    }
    "...".to_string()
}

pub fn has_p4_marker(path: &Path) -> bool {
    path.join(".p4config").exists()
        || path.join(".p4config.txt").exists()
        || path.join("p4config").exists()
        || path.join("p4config.txt").exists()
        || path.join(".p4ignore").exists()
        || path.join(".p4ignore.txt").exists()
}

pub fn read_snapshot(cfg: &P4Config) -> P4Snapshot {
    let mut snap = P4Snapshot::default();

    match run_p4(cfg, &["-V"]) {
        Ok(_) => snap.p4_available = true,
        Err(e) => {
            snap.p4_available = false;
            snap.error = Some(e);
            return snap;
        }
    }

    match run_p4(cfg, &["info"]) {
        Ok(out) => {
            for line in out.lines() {
                if let Some((k, v)) = line.split_once(':') {
                    let key = k.trim().to_string();
                    let val = v.trim().to_string();
                    if !key.is_empty() {
                        snap.info.insert(key, val);
                    }
                }
            }
        }
        Err(e) => {
            snap.error = Some(e);
            return snap;
        }
    }

    // Run `p4 opened` and `p4 changes -m 40 -l <workspace_scope>` in parallel.
    // Strictly scoped to the active workspace's stream/client view so other depots are never scanned.
    let changes_scope = workspace_depot_scope(cfg, snap.info.get("Client stream").map(String::as_str));
    let (opened_res, changes_res) = std::thread::scope(|s| {
        let h1 = s.spawn(|| run_p4(cfg, &["opened"]));
        let h2 = s.spawn(|| run_p4(cfg, &["changes", "-m", "40", "-l", &changes_scope]));
        (h1.join().unwrap_or(Err(String::new())), h2.join().unwrap_or(Err(String::new())))
    });

    if let Ok(out) = opened_res {
        for line in out.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.contains("File(s) not opened") {
                continue;
            }
            let (depot_part, rest) = trimmed.split_once(" - ").unwrap_or((trimmed, ""));
            let action;
            let mut change = String::new();
            let mut file_type = String::new();
            if let Some((before_type, type_part)) = rest.split_once('(') {
                file_type = type_part.trim_end_matches(')').to_string();
                let mut tokens = before_type.split_whitespace();
                action = tokens.next().unwrap_or("").to_string();
                change = tokens.collect::<Vec<_>>().join(" ");
            } else {
                action = rest.to_string();
            }
            snap.opened.push(P4OpenedFile {
                depot_path: depot_part.to_string(),
                action,
                change,
                file_type,
            });
        }
    }

    if let Ok(out) = changes_res {
        let mut current: Option<P4Changelist> = None;
        for line in out.lines() {
            if line.starts_with("Change ") {
                if let Some(c) = current.take() {
                    snap.changes.push(c);
                }
                let parts: Vec<&str> = line.split_whitespace().collect();
                let number = parts.get(1).copied().unwrap_or("").to_string();
                let date = parts.get(3).copied().unwrap_or("").to_string();
                let user_client = parts.get(5).copied().unwrap_or("").to_string();
                let status = if line.contains("*pending*") {
                    "pending".into()
                } else {
                    "submitted".into()
                };
                current = Some(P4Changelist {
                    number,
                    date,
                    user_client,
                    status,
                    description: String::new(),
                });
            } else if let Some(ref mut c) = current {
                let t = line.trim();
                if !t.is_empty() {
                    if !c.description.is_empty() {
                        c.description.push(' ');
                    }
                    c.description.push_str(t);
                }
            }
        }
        if let Some(c) = current {
            snap.changes.push(c);
        }
    }

    let client_name = snap
        .info
        .get("Client name")
        .cloned()
        .unwrap_or_else(|| cfg.client.clone());
    if !client_name.trim().is_empty() {
        if let Ok(pending_out) = run_p4(cfg, &["changes", "-s", "pending", "-c", client_name.trim()]) {
            for line in pending_out.lines() {
                let t = line.trim();
                if !t.starts_with("Change ") {
                    continue;
                }
                let parts: Vec<&str> = t.split_whitespace().collect();
                let number = parts.get(1).copied().unwrap_or("").to_string();
                let date = parts.get(3).copied().unwrap_or("").to_string();
                let user_client = parts.get(5).copied().unwrap_or("").to_string();
                let description = t.split('\'').nth(1).unwrap_or("").trim().to_string();
                snap.pending_changes.push(P4Changelist {
                    number,
                    date,
                    user_client,
                    status: "pending".into(),
                    description,
                });
            }
        }
    }

    snap
}

/// Build fast code+asset scan scopes (`Source`, `Content`, `Config`, `Plugins`)
/// from the workspace root and immediate `*.uproject` subfolders.
/// Falls back to workspace root (`<ws>/...`) so Perforce stream mappings like `Engine/` are never skipped.

pub fn login(cfg: &P4Config, password: &str) -> Result<String, String> {
    use std::io::Write;
    use std::process::Stdio;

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
    cmd.arg("login")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Failed to start p4 login: {e}"))?;

    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(password.as_bytes());
        let _ = stdin.write_all(b"\n");
    }

    let out = child
        .wait_with_output()
        .map_err(|e| format!("p4 login failed: {e}"))?;
    let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();

    if out.status.success() {
        Ok(if !stdout.is_empty() {
            stdout
        } else {
            "Logged in.".into()
        })
    } else {
        Err(if !stderr.is_empty() { stderr } else { stdout })
    }
}

#[derive(Debug, Clone, Default)]
pub struct P4DetectedDefaults {
    pub port: String,
    pub user: String,
    pub client: String,
    pub ticket_status: Option<String>,
}

/// Detect system/workspace Perforce settings via `p4 set` and check existing ticket via `p4 login -s`.
/// Uses native Perforce session tickets (never reads or stores plaintext passwords).
pub fn detect_defaults(workspace_dir: &str) -> P4DetectedDefaults {
    let mut cfg = P4Config {
        workspace_dir: workspace_dir.trim().to_string(),
        ..Default::default()
    };
    let mut out = P4DetectedDefaults::default();

    if let Ok(set_out) = run_p4(&cfg, &["set"]) {
        for line in set_out.lines() {
            let trimmed = line.trim();
            if let Some((k, rest)) = trimmed.split_once('=') {
                let val = rest.split(" (").next().unwrap_or(rest).trim().to_string();
                match k.trim() {
                    "P4PORT" => out.port = val,
                    "P4USER" => out.user = val,
                    "P4CLIENT" => out.client = val,
                    _ => {}
                }
            }
        }
    }

    cfg.port = out.port.clone();
    cfg.user = out.user.clone();
    cfg.client = out.client.clone();

    if let Ok(ticket) = run_p4(&cfg, &["login", "-s"]) {
        let t = ticket.trim();
        if !t.is_empty() {
            out.ticket_status = Some(t.to_string());
        }
    }

    out
}

mod depot;
mod guard;
mod status;
mod storage;
mod upload;
#[cfg(test)]
mod tests;
pub use depot::*;
pub use guard::*;
pub use status::*;
pub use storage::*;
pub use upload::*;
