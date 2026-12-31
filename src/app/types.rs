use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]

pub enum Page {
    Overview,
    Perforce,
    Compare,
    Activity,
    Mcp,
    Settings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsTab {
    Setup,
    Updates,
    Shortcuts,
    Changelog,
}

#[derive(Debug, Clone)]
pub struct UpdateInfo {
    pub latest_tag: String,
    pub html_url: String,
    pub download_url: String,
    pub published_at: String,
    pub body: String,
    pub is_newer: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompareMode {
    Local,
    P4Depot,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScopeTarget {
    All,
    Project,
    Engine,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct KeyBindings {
    pub quick_find: String,
    pub next_file: String,
    pub prev_file: String,
    pub review_and_next: String,
    pub next_hunk: String,
    pub prev_hunk: String,
    pub save_edit: String,
    pub zoom_in: String,
    pub zoom_out: String,
    pub zoom_reset: String,
}

impl Default for KeyBindings {
    fn default() -> Self {
        Self {
            quick_find: "Ctrl+F".into(),
            next_file: "Down".into(),
            prev_file: "Up".into(),
            review_and_next: "Space".into(),
            next_hunk: "Alt+Down".into(),
            prev_hunk: "Alt+Up".into(),
            save_edit: "Ctrl+S".into(),
            zoom_in: "Ctrl+Plus".into(),
            zoom_out: "Ctrl+Minus".into(),
            zoom_reset: "Ctrl+0".into(),
        }
    }
}

pub fn shortcut_pressed(ctx: &egui::Context, spec: &str) -> bool {
    let s = spec.trim();
    if s.is_empty() {
        return false;
    }
    let mut need_ctrl = false;
    let mut need_alt = false;
    let mut need_shift = false;
    let mut key_tok = "";
    for part in s.split('+') {
        let t = part.trim();
        match t.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => need_ctrl = true,
            "alt" => need_alt = true,
            "shift" => need_shift = true,
            _ => key_tok = t,
        }
    }
    if key_tok.is_empty() {
        return false;
    }
    let k_low = key_tok.to_ascii_lowercase();
    ctx.input(|i| {
        if i.modifiers.ctrl != need_ctrl
            || i.modifiers.alt != need_alt
            || i.modifiers.shift != need_shift
        {
            return false;
        }
        match k_low.as_str() {
            "down" | "arrowdown" => i.key_pressed(egui::Key::ArrowDown),
            "up" | "arrowup" => i.key_pressed(egui::Key::ArrowUp),
            "left" | "arrowleft" => i.key_pressed(egui::Key::ArrowLeft),
            "right" | "arrowright" => i.key_pressed(egui::Key::ArrowRight),
            "space" => i.key_pressed(egui::Key::Space),
            "enter" => i.key_pressed(egui::Key::Enter),
            "plus" | "=" | "equals" => {
                i.key_pressed(egui::Key::Plus) || i.key_pressed(egui::Key::Equals)
            }
            "minus" | "-" => i.key_pressed(egui::Key::Minus),
            "0" | "num0" => i.key_pressed(egui::Key::Num0),
            "f" => i.key_pressed(egui::Key::F),
            "s" => i.key_pressed(egui::Key::S),
            "j" => i.key_pressed(egui::Key::J),
            "k" => i.key_pressed(egui::Key::K),
            "n" => i.key_pressed(egui::Key::N),
            "p" => i.key_pressed(egui::Key::P),
            "r" => i.key_pressed(egui::Key::R),
            "e" => i.key_pressed(egui::Key::E),
            other => {
                if let Some(k) = egui::Key::from_name(other) {
                    i.key_pressed(k)
                } else {
                    false
                }
            }
        }
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompareFilter {
    Changed,
    Modified,
    OnlyLeft,
    OnlyRight,
    Binary,
    All,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiffMode {
    SideBySide,
    Unified,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum P4SubTab {
    Files,
    Depot,
    Pending,
    Storage,
    Team,
    Changes,
    Info,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum P4RightTab {
    Diff,
    Edit,
    History,
    Blame,
}

#[derive(Debug, Clone)]
pub enum P4ConfirmAction {
    Revert {
        path: String,
        unchanged_only: bool,
    },
    SyncApply {
        scope: String,
        preview_lines: Vec<String>,
    },
    ReconcileApply {
        scope: String,
        preview_lines: Vec<String>,
    },
    LockedBinaryEdit {
        path: String,
        lockers: Vec<String>,
    },
    Unshelve,
    NewChangelist,
    ResolveConflicts {
        scope: String,
        lines: Vec<String>,
    },
    Submit,
    ResumeQueue,
    PublishShelved,
    SwitchStream {
        stream: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum P4FilesFilter {
    All,
    Changed,
    Opened,
    Code,
}

#[derive(Debug, Clone)]
pub struct P4RowItem {
    pub full_path: String,
    pub rel_path: String,
    pub tag: &'static str,
    pub col: Color32,
    pub kind: CompareFilter,
}

#[derive(Debug, Clone)]
pub struct FlatTreeRow {
    pub is_folder: bool,
    pub depth: usize,
    pub name: String,
    pub full_path: String,
    pub is_expanded: bool,
    pub count_changed: usize,
    pub count_mod: usize,
    pub count_left: usize,
    pub count_right: usize,
    pub count_bin: usize,
    pub count_total: usize,
    pub status: CompareStatus,
    pub left_size: Option<u64>,
    pub right_size: Option<u64>,
}

#[derive(Default)]
pub(super) struct TempFolder<'a> {
    subfolders: BTreeMap<String, TempFolder<'a>>,
    files: Vec<(String, &'a CompareEntry)>,
    changed: usize,
    modified: usize,
    only_left: usize,
    only_right: usize,
    binary: usize,
    total: usize,
}

impl<'a> TempFolder<'a> {
    pub(super) fn insert(&mut self, parts: &[&str], entry: &'a CompareEntry) {
        self.total += 1;
        match entry.status {
            CompareStatus::Modified => {
                self.changed += 1;
                self.modified += 1;
            }
            CompareStatus::OnlyLeft => {
                self.changed += 1;
                self.only_left += 1;
            }
            CompareStatus::OnlyRight => {
                self.changed += 1;
                self.only_right += 1;
            }
            CompareStatus::BinaryDiff => {
                self.changed += 1;
                self.binary += 1;
            }
            CompareStatus::Identical => {}
        }
        if parts.len() == 1 {
            self.files.push((parts[0].to_string(), entry));
        } else {
            self.subfolders
                .entry(parts[0].to_string())
                .or_default()
                .insert(&parts[1..], entry);
        }
    }

    pub(super) fn flatten(
        &self,
        depth: usize,
        prefix: &str,
        collapsed: &HashSet<String>,
        out: &mut Vec<FlatTreeRow>,
    ) {
        for (name, sub) in &self.subfolders {
            let full = if prefix.is_empty() {
                name.clone()
            } else {
                format!("{prefix}/{name}")
            };
            let mut display_name = name.clone();
            let mut cur_full = full;
            let mut cur_sub = sub;
            if depth > 0 {
                while cur_sub.files.is_empty() && cur_sub.subfolders.len() == 1 {
                    if let Some((child_name, child_sub)) = cur_sub.subfolders.iter().next() {
                        display_name.push('/');
                        display_name.push_str(child_name);
                        cur_full.push('/');
                        cur_full.push_str(child_name);
                        cur_sub = child_sub;
                    } else {
                        break;
                    }
                }
            }
            let is_expanded = !collapsed.contains(&cur_full);
            out.push(FlatTreeRow {
                is_folder: true,
                depth,
                name: display_name,
                full_path: cur_full.clone(),
                is_expanded,
                count_changed: cur_sub.changed,
                count_mod: cur_sub.modified,
                count_left: cur_sub.only_left,
                count_right: cur_sub.only_right,
                count_bin: cur_sub.binary,
                count_total: cur_sub.total,
                status: CompareStatus::Identical,
                left_size: None,
                right_size: None,
            });
            if is_expanded {
                cur_sub.flatten(depth + 1, &cur_full, collapsed, out);
            }
        }
        for (fname, entry) in &self.files {
            out.push(FlatTreeRow {
                is_folder: false,
                depth,
                name: fname.clone(),
                full_path: entry.rel_path.clone(),
                is_expanded: false,
                count_changed: 0,
                count_mod: 0,
                count_left: 0,
                count_right: 0,
                count_bin: 0,
                count_total: 0,
                status: entry.status,
                left_size: entry.left_size,
                right_size: entry.right_size,
            });
        }
    }
}

pub(super) fn default_true() -> bool {
    true
}

pub(super) const MAX_GUI_ENTRIES: usize = 50_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConsoleLogLevel {
    Cmd,
    Info,
    Ok,
    Warn,
    Err,
}

#[derive(Debug, Clone)]
pub struct ConsoleLogEntry {
    pub time: String,
    pub level: ConsoleLogLevel,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiSubmitRequest {
    pub id: String,
    pub description: String,
    #[serde(default)]
    pub files: Vec<String>,
    #[serde(default = "default_batch_size")]
    pub batch_size: usize,
    #[serde(default = "default_true")]
    pub auto_batch: bool,
    #[serde(default)]
    pub ai_note: String,
}

pub(super) fn default_batch_size() -> usize {
    100
}


pub(super) enum WorkerMsg {
    CompareBatch(u64, Vec<CompareEntry>),
    CompareDone(u64, Result<CompareStats, String>),
    DiffDone(u64, FileDiffResult),
    P4Done(P4Snapshot),
    P4StatusLine(u64, String),
    P4StatusDone(u64, Result<usize, String>),
    P4DiffDone(String, Result<FileDiffResult, String>),
    P4ClDone(String, String, Vec<vcs_p4::P4DescribeFile>),
    P4LoginDone(Result<String, String>),
    P4DefaultsDone(vcs_p4::P4DetectedDefaults),
    P4DepotDone(String, Result<Vec<vcs_p4::P4DepotEntry>, String>),
    P4DepotTreeNodeDone(String, Result<Vec<vcs_p4::P4DepotEntry>, String>),
    P4DepotActivityDone(vcs_p4::P4DepotNodeActivity),
    P4FileMetaDone(String, Option<vcs_p4::P4FileMeta>, Vec<vcs_p4::P4FileLogEntry>),
    P4AnnotateDone(String, Result<Vec<vcs_p4::P4AnnotateLine>, String>),
    P4TeamDone(Vec<vcs_p4::P4TeamOpened>, Vec<vcs_p4::P4StreamClient>, Option<String>),
    P4PreviewDone(String, String, Result<Vec<String>, String>),
    P4WriteDone(String, Result<String, String>),
    ConsoleLine(ConsoleLogEntry),
    BatchProgress {
        batch_done: usize,
        total_batches: usize,
        files_done: usize,
        total_files: usize,
        bytes_done: u64,
        total_bytes: u64,
    },
    CompareSilentDone(String, Vec<CompareEntry>, CompareStats, bool),
    P4SilentDone(String, Vec<String>),
    P4HealthDone(vcs_p4::P4IgnoreStatus, Vec<vcs_p4::StorageFolderStat>),
    P4FolderDrillDone(PathBuf, Vec<vcs_p4::StorageFolderStat>),
    P4CacheLoaded(Vec<String>),
    P4SubmitConflictDone(Result<Vec<String>, String>),
    P4BenchmarkDone(Result<vcs_p4::NetworkBenchmarkResult, String>),
    P4PreviewLoaded(u8, Vec<vcs_p4::UploadGuardItem>),
    P4ShelveBatchProgress {
        batch_done: usize,
        total_batches: usize,
        files_done: usize,
        total_files: usize,
        bytes_done: u64,
        total_bytes: u64,
        cl_num: Option<String>,
    },
    P4ShelveDone(Vec<String>),
    P4LockCheckDone(Vec<String>),
    P4BatchFailed {
        desc: String,
        batches: Vec<vcs_p4::UploadBatch>,
        failed_idx: usize,
        error: String,
    },
    CompareStorageDone(Option<PathBuf>, Vec<vcs_p4::StorageFolderStat>),
    UpdateCheckDone(Result<UpdateInfo, String>),
    ActivityLogsDone(Vec<crate::activity_db::EditLogRow>, Vec<String>),
    ActivityDiffDone(String, Option<String>),
}

