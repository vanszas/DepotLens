use super::*;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct WorkspaceProfile {
    pub name: String,
    pub p4_workspace: String,
    pub p4_port: String,
    pub p4_user: String,
    pub p4_client: String,
    pub left_path: String,
    pub right_path: String,
}

#[derive(Debug, Serialize, Deserialize, Default)]
pub(super) struct SavedConfig {
    pub(super) left_path: String,
    pub(super) right_path: String,
    pub(super) p4_workspace: String,
    pub(super) p4_port: String,
    pub(super) p4_user: String,
    pub(super) p4_client: String,
    pub(super) recent_paths: Vec<String>,
    #[serde(default)]
    pub(super) ui_zoom: f32,
    #[serde(default)]
    pub(super) keybindings: KeyBindings,
    #[serde(default)]
    pub(super) github_repo: String,
    #[serde(default = "default_true")]
    pub(super) show_file_sizes: bool,
    #[serde(default = "default_compare_split")]
    pub(super) compare_split_ratio: f32,
    #[serde(default = "default_p4_split")]
    pub(super) p4_split_ratio: f32,
    #[serde(default = "default_review_split")]
    pub(super) p4_review_split_ratio: f32,
    #[serde(default = "default_true")]
    pub(super) p4_review_show_hero: bool,
    #[serde(default = "default_true")]
    pub(super) p4_review_show_phases: bool,
    #[serde(default = "default_console_h")]
    pub(super) console_height: f32,
    #[serde(default = "default_commit_h")]
    pub(super) p4_commit_panel_h: f32,
    #[serde(default)]
    pub(super) profiles: Vec<WorkspaceProfile>,
    #[serde(default)]
    pub(super) active_profile: String,
}

fn default_compare_split() -> f32 { 0.30 }
fn default_p4_split() -> f32 { 0.32 }
fn default_review_split() -> f32 { 0.34 }
fn default_console_h() -> f32 { 190.0 }
fn default_commit_h() -> f32 { 178.0 }


pub fn app_data_dir() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|d| PathBuf::from(d).join("DepotLens"))
}

pub fn ai_submit_request_path() -> Option<PathBuf> {
    app_data_dir().map(|d| d.join("ai_submit_request.json"))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedUploadQueue {
    pub is_shelve: bool,
    pub description: String,
    pub use_parallel: bool,
    pub batches: Vec<vcs_p4::UploadBatch>,
    pub next_phase_idx: usize,
    pub shelved_cls: Vec<String>,
}

pub fn upload_queue_path() -> Option<PathBuf> {
    app_data_dir().map(|d| d.join("upload_queue.json"))
}

pub fn save_upload_queue(q: &SavedUploadQueue) {
    if let Some(p) = upload_queue_path() {
        if let Some(parent) = p.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string(q) {
            let _ = std::fs::write(p, json);
        }
    }
}

pub fn load_upload_queue() -> Option<SavedUploadQueue> {
    let p = upload_queue_path()?;
    let raw = std::fs::read_to_string(p).ok()?;
    serde_json::from_str(&raw).ok()
}

pub fn clear_upload_queue() {
    if let Some(p) = upload_queue_path() {
        let _ = std::fs::remove_file(p);
    }
}

pub fn live_console_log_path() -> Option<PathBuf> {
    app_data_dir().map(|d| d.join("live_console.log"))
}

pub(super) fn console_level_from_str(s: &str) -> ConsoleLogLevel {
    match s {
        "CMD" => ConsoleLogLevel::Cmd,
        "OK" => ConsoleLogLevel::Ok,
        "WARN" => ConsoleLogLevel::Warn,
        "ERR" => ConsoleLogLevel::Err,
        _ => ConsoleLogLevel::Info,
    }
}

pub(super) fn current_hms() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    // Approximate local wall clock via Windows offset not required for log ordering; format UTC+7 fallback or HH:MM:SS.
    let s = secs % 86400;
    let h = s / 3600;
    let m = (s % 3600) / 60;
    let sec = s % 60;
    format!("{h:02}:{m:02}:{sec:02}")
}


pub(super) fn compute_p4_badge(path_str: &str) -> (&'static str, Color32, Color32) {
    let p = Path::new(path_str);
    if !p.is_dir() {
        ("MISSING", theme::ERROR, theme::ERROR_BG)
    } else if vcs_p4::has_p4_marker(p) {
        ("P4", theme::WARN, theme::WARN_BG)
    } else {
        ("DIR", theme::MUTED, theme::BTN)
    }
}

pub(super) fn config_path() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|d| PathBuf::from(d).join("DepotLens").join("config.json"))
}

pub(super) fn load_config() -> SavedConfig {
    if let Some(p) = config_path() {
        if let Ok(s) = std::fs::read_to_string(&p) {
            if let Ok(cfg) = serde_json::from_str(&s) {
                return cfg;
            }
        }
    }
    // Seamless fallback to legacy config path before rename to DepotLens
    std::env::var_os("APPDATA")
        .map(|d| PathBuf::from(d).join("Versioning").join("config.json"))
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

#[derive(Serialize, Deserialize)]
pub(super) struct CachedScan {
    pub(super) stats: CompareStats,
    pub(super) entries: Vec<CompareEntry>,
}

pub(super) fn scan_cache_key(
    left: &str,
    right: &str,
    ignore_noise: bool,
    verify_hash: bool,
    ignore_eol: bool,
    game_only: bool,
    include_identical: bool,
) -> String {
    let raw = format!(
        "{}|{}|{}|{}|{}|{}|{}",
        left.trim().to_ascii_lowercase(),
        right.trim().to_ascii_lowercase(),
        ignore_noise,
        verify_hash,
        ignore_eol,
        game_only,
        include_identical
    );
    let h = xxhash_rust::xxh3::xxh3_64(raw.as_bytes());
    format!("{h:016x}")
}

pub(super) fn scan_cache_path(key: &str) -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|d| {
        PathBuf::from(d)
            .join("DepotLens")
            .join("scan_cache")
            .join(format!("{key}.json"))
    })
}

pub(super) fn load_scan_cache(key: &str) -> Option<CachedScan> {
    let p = scan_cache_path(key)?;
    let data = std::fs::read_to_string(p).ok()?;
    serde_json::from_str(&data).ok()
}

pub(super) fn save_scan_cache(key: &str, scan: &CachedScan) {
    let Some(p) = scan_cache_path(key) else {
        return;
    };
    if let Some(dir) = p.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(json) = serde_json::to_string(scan) {
        let tmp = p.with_extension("json.tmp");
        if std::fs::write(&tmp, json).is_ok() {
            let _ = std::fs::rename(&tmp, &p);
        }
    }
}

pub(super) fn p4_cache_key(ws: &str, client: &str, target: ScopeTarget, code_only: bool) -> String {
    let raw = format!(
        "p4|{}|{}|{target:?}|{code_only}",
        ws.trim().to_ascii_lowercase(),
        client.trim().to_ascii_lowercase()
    );
    let h = xxhash_rust::xxh3::xxh3_64(raw.as_bytes());
    format!("p4_{h:016x}")
}

pub(super) fn load_p4_scan_cache(key: &str) -> Option<Vec<String>> {
    let p = scan_cache_path(key)?;
    let data = std::fs::read_to_string(p).ok()?;
    serde_json::from_str(&data).ok()
}

pub(super) fn save_p4_scan_cache(key: &str, lines: &[String]) {
    let Some(p) = scan_cache_path(key) else {
        return;
    };
    if let Some(dir) = p.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(json) = serde_json::to_string(lines) {
        let tmp = p.with_extension("json.tmp");
        if std::fs::write(&tmp, json).is_ok() {
            let _ = std::fs::rename(&tmp, &p);
        }
    }
}

pub(super) fn storage_cache_key(ws: &str) -> String {
    let raw = format!("storage_v3|{}", ws.trim().to_ascii_lowercase());
    let h = xxhash_rust::xxh3::xxh3_64(raw.as_bytes());
    format!("storage_{h:016x}")
}

pub(super) fn load_storage_cache(ws: &str) -> Option<Vec<vcs_p4::StorageFolderStat>> {
    if ws.trim().is_empty() {
        return None;
    }
    let p = scan_cache_path(&storage_cache_key(ws))?;
    let data = std::fs::read_to_string(p).ok()?;
    serde_json::from_str(&data).ok()
}

pub(super) fn save_storage_cache(ws: &str, stats: &[vcs_p4::StorageFolderStat]) {
    if ws.trim().is_empty() {
        return;
    }
    let Some(p) = scan_cache_path(&storage_cache_key(ws)) else {
        return;
    };
    if let Some(dir) = p.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(json) = serde_json::to_string(stats) {
        let tmp = p.with_extension("json.tmp");
        if std::fs::write(&tmp, json).is_ok() {
            let _ = std::fs::rename(&tmp, &p);
        }
    }
}

impl VersioningApp {
    pub fn refresh_badge_cache(&mut self) {
        self.vcs_badge_cache.clear();
        let mut paths = Vec::with_capacity(self.recent_paths.len() + 2);
        paths.push(self.left_path.clone());
        paths.push(self.right_path.clone());
        paths.extend(self.recent_paths.iter().cloned());
        for raw in paths {
            let trimmed = raw.trim().to_string();
            if trimmed.is_empty() || self.vcs_badge_cache.contains_key(&trimmed) {
                continue;
            }
            let badge = compute_p4_badge(&trimmed);
            self.vcs_badge_cache.insert(trimmed, badge);
        }
    }

    pub fn cached_p4_badge(&mut self, path_str: &str) -> (&'static str, Color32, Color32) {
        let trimmed = path_str.trim();
        if trimmed.is_empty() {
            return ("EMPTY", theme::MUTED, theme::BTN);
        }
        if let Some(&b) = self.vcs_badge_cache.get(trimmed) {
            return b;
        }
        let b = compute_p4_badge(trimmed);
        self.vcs_badge_cache.insert(trimmed.to_string(), b);
        b
    }

    fn push_recent(&mut self, path: &str) {
        let p = path.trim();
        if p.is_empty() {
            return;
        }
        self.recent_paths.retain(|x| !x.eq_ignore_ascii_case(p));
        self.recent_paths.insert(0, p.to_string());
        self.recent_paths.truncate(8);
    }

    pub fn save_config(&mut self) {
        let lp = self.left_path.clone();
        let rp = self.right_path.clone();
        self.push_recent(&rp);
        self.push_recent(&lp);
        self.refresh_badge_cache();

        let cfg = SavedConfig {
            left_path: self.left_path.clone(),
            right_path: self.right_path.clone(),
            p4_workspace: self.p4_config.workspace_dir.clone(),
            p4_port: self.p4_config.port.clone(),
            p4_user: self.p4_config.user.clone(),
            p4_client: self.p4_config.client.clone(),
            recent_paths: self.recent_paths.clone(),
            ui_zoom: self.ui_zoom,
            keybindings: self.keybindings.clone(),
            github_repo: self.github_repo.clone(),
            show_file_sizes: self.show_file_sizes,
            compare_split_ratio: self.compare_split_ratio,
            p4_split_ratio: self.p4_split_ratio,
            p4_review_split_ratio: self.p4_review_split_ratio,
            p4_review_show_hero: self.p4_review_show_hero,
            p4_review_show_phases: self.p4_review_show_phases,
            console_height: self.console_height,
            p4_commit_panel_h: self.p4_commit_panel_h,
            profiles: self.workspace_profiles.clone(),
            active_profile: self.active_profile_name.clone(),
        };
        if let Some(path) = config_path() {
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            if let Ok(json) = serde_json::to_string_pretty(&cfg) {
                let _ = std::fs::write(path, json);
            }
        }
    }


    pub fn save_current_as_profile(&mut self, name: String) {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return;
        }
        let prof = WorkspaceProfile {
            name: trimmed.to_string(),
            p4_workspace: self.p4_config.workspace_dir.clone(),
            p4_port: self.p4_config.port.clone(),
            p4_user: self.p4_config.user.clone(),
            p4_client: self.p4_config.client.clone(),
            left_path: self.left_path.clone(),
            right_path: self.right_path.clone(),
        };
        if let Some(existing) = self
            .workspace_profiles
            .iter_mut()
            .find(|p| p.name.eq_ignore_ascii_case(trimmed))
        {
            *existing = prof;
        } else {
            self.workspace_profiles.push(prof);
        }
        self.active_profile_name = trimmed.to_string();
        self.status_banner = format!("Saved profile: {trimmed}");
        self.save_config();
    }

    pub fn apply_workspace_profile(&mut self, name: &str) {
        let Some(prof) = self
            .workspace_profiles
            .iter()
            .find(|p| p.name == name)
            .cloned()
        else {
            return;
        };
        self.p4_config.workspace_dir = prof.p4_workspace;
        self.p4_config.port = prof.p4_port;
        self.p4_config.user = prof.p4_user;
        self.p4_config.client = prof.p4_client;
        self.left_path = prof.left_path;
        self.right_path = prof.right_path;
        self.active_profile_name = prof.name.clone();
        self.p4_depot_tree_cache.clear();
        self.save_config();
        self.refresh_p4();
        self.status_banner = format!("Switched to profile: {}", prof.name);
    }

    pub fn delete_workspace_profile(&mut self, name: &str) {
        self.workspace_profiles.retain(|p| p.name != name);
        if self.active_profile_name == name {
            self.active_profile_name.clear();
        }
        self.save_config();
    }

    pub fn check_github_update(&mut self) {
        let mut slug = self.github_repo.trim().to_string();
        if let Some(rest) = slug.strip_prefix("https://github.com/") {
            slug = rest.to_string();
        } else if let Some(rest) = slug.strip_prefix("http://github.com/") {
            slug = rest.to_string();
        }
        slug = slug.trim_end_matches('/').trim_end_matches(".git").to_string();
        let valid = slug.split('/').count() == 2
            && slug
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '/'));
        if !valid {
            self.update_check_result =
                Some(Err("Enter GitHub repo as owner/repo".to_string()));
            return;
        }
        self.update_check_busy = true;
        self.update_check_result = None;
        let tx = self.tx.clone();
        thread::spawn(move || {
            let url = format!("https://api.github.com/repos/{slug}/releases/latest");
            let ps_script = format!(
                "Invoke-RestMethod -Uri '{url}' -Headers @{{ 'User-Agent'='Versioning-App'; 'Accept'='application/vnd.github+json' }} | Select-Object tag_name,html_url,published_at,body,assets | ConvertTo-Json -Compress -Depth 4"
            );
            let mut cmd = std::process::Command::new("powershell");
            cmd.args(["-NoProfile", "-Command", &ps_script]);
            #[cfg(target_os = "windows")]
            {
                use std::os::windows::process::CommandExt;
                cmd.creation_flags(0x0800_0000);
            }
            let res = match cmd.output() {
                Ok(out) if out.status.success() => {
                    let s = String::from_utf8_lossy(&out.stdout);
                    match serde_json::from_str::<serde_json::Value>(s.trim()) {
                        Ok(v) => {
                            let tag = v["tag_name"].as_str().unwrap_or("").to_string();
                            let html = v["html_url"].as_str().unwrap_or("").to_string();
                            let download_url = v["assets"]
                                .as_array()
                                .and_then(|arr| {
                                    arr.iter().find_map(|a| {
                                        let name = a["name"].as_str().unwrap_or("").to_ascii_lowercase();
                                        if name.ends_with(".exe") || name.ends_with(".zip") {
                                            a["browser_download_url"].as_str().map(|s| s.to_string())
                                        } else {
                                            None
                                        }
                                    })
                                })
                                .unwrap_or_default();
                            let pub_at = v["published_at"]
                                .as_str()
                                .unwrap_or("")
                                .chars()
                                .take(10)
                                .collect::<String>();
                            let body = v["body"].as_str().unwrap_or("").to_string();
                            let parse_ver = |raw: &str| -> (u32, u32, u32) {
                                let t = raw.trim().trim_start_matches(['v', 'V']);
                                let mut it = t.split('.').map(|p| {
                                    p.chars()
                                        .take_while(|c| c.is_ascii_digit())
                                        .collect::<String>()
                                        .parse::<u32>()
                                        .unwrap_or(0)
                                });
                                (
                                    it.next().unwrap_or(0),
                                    it.next().unwrap_or(0),
                                    it.next().unwrap_or(0),
                                )
                            };
                            let is_newer =
                                parse_ver(&tag) > parse_ver(env!("CARGO_PKG_VERSION"));
                            Ok(UpdateInfo {
                                latest_tag: tag,
                                html_url: html,
                                download_url,
                                published_at: pub_at,
                                body,
                                is_newer,
                            })
                        }
                        Err(e) => Err(format!("Failed to parse GitHub response: {e}")),
                    }
                }
                Ok(out) => {
                    let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
                    Err(if err.is_empty() {
                        format!("GitHub check failed (exit {:?})", out.status.code())
                    } else {
                        err
                    })
                }
                Err(e) => Err(format!("Failed to run update check: {e}")),
            };
            let _ = tx.send(WorkerMsg::UpdateCheckDone(res));
        });
    }

    pub fn install_update_and_restart(&mut self, download_url: String) {
        let Ok(exe) = std::env::current_exe() else {
            self.update_check_result = Some(Err("Cannot determine current exe path.".into()));
            return;
        };
        let exe_str = exe.to_string_lossy().to_string();
        let pid = std::process::id();
        let is_zip = download_url.to_ascii_lowercase().ends_with(".zip");
        let ps = if is_zip {
            format!(
                "$ErrorActionPreference='Stop'; \
                 $tmp=Join-Path $env:TEMP 'versioning_update.zip'; \
                 $dir=Join-Path $env:TEMP 'versioning_update_dir'; \
                 Invoke-WebRequest -Uri '{download_url}' -OutFile $tmp -UseBasicParsing; \
                 if (Test-Path $dir) {{ Remove-Item $dir -Recurse -Force }}; \
                 Expand-Archive -Path $tmp -DestinationPath $dir -Force; \
                 $newExe=Get-ChildItem -Path $dir -Filter '*.exe' -Recurse | Select-Object -First 1; \
                 Wait-Process -Id {pid} -Timeout 5 -ErrorAction SilentlyContinue; \
                 Start-Sleep -Milliseconds 600; \
                 if ($newExe) {{ Copy-Item -Force $newExe.FullName '{exe_str}' }}; \
                 Start-Process -FilePath 'explorer.exe' -ArgumentList '\"{exe_str}\"';"
            )
        } else {
            format!(
                "$ErrorActionPreference='Stop'; \
                 $tmp=Join-Path $env:TEMP 'versioning_update.exe'; \
                 Invoke-WebRequest -Uri '{download_url}' -OutFile $tmp -UseBasicParsing; \
                 Wait-Process -Id {pid} -Timeout 5 -ErrorAction SilentlyContinue; \
                 Start-Sleep -Milliseconds 600; \
                 Copy-Item -Force $tmp '{exe_str}'; \
                 Start-Process -FilePath 'explorer.exe' -ArgumentList '\"{exe_str}\"';"
            )
        };
        let mut cmd = std::process::Command::new("powershell");
        cmd.args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &ps]);
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        if cmd.spawn().is_ok() {
            std::process::exit(0);
        } else {
            self.update_check_result = Some(Err("Failed to launch updater process.".into()));
        }
    }


}
