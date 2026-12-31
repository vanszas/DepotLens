use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use similar::{ChangeTag, TextDiff};
use std::cmp::Ordering as CmpOrdering;
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, AtomicUsize, Ordering};
use std::time::Instant;
use xxhash_rust::xxh3::{Xxh3, xxh3_64};

use crate::win_walk::{self, FileMeta};

pub const DEFAULT_IGNORES: &[&str] = &[
    ".git",
    ".vs",
    ".ugs",
    ".idea",
    ".vscode",
    "node_modules",
    "target",
    "Intermediate",
    "Binaries",
    "Saved",
    "DerivedDataCache",
    "Packages",
    "Package",
    "Build",
    "__pycache__",
];

const CODE_EXTS: &[&str] = &[
    "h", "hpp", "hh", "inl", "c", "cc", "cpp", "cxx", "cs", "m", "mm", "swift", "ini", "cfg", "json", "xml", "yaml",
    "yml", "toml", "uproject", "uplugin", "uprojectdirs", "usf", "ush", "hlsl", "py", "rs", "ts",
    "tsx", "js", "jsx", "css", "html", "bat", "cmd", "ps1", "sh", "command", "md", "txt",
];

pub fn is_code_ext(path: &str) -> bool {
    path.rsplit_once('.')
        .map(|(_, ext)| CODE_EXTS.contains(&ext.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

const BINARY_EXTS: &[&str] = &[
    "uasset", "umap", "png", "jpg", "jpeg", "tga", "psd", "exr", "hdr", "fbx", "obj", "blend",
    "glb", "gltf", "wav", "mp3", "ogg", "mp4", "exe", "dll", "so", "lib", "a", "dylib", "bin",
    "dat", "pak", "zip", "tar", "gz", "7z", "rar", "pdf", "xlsx", "docx", "bmp", "webp", "ico",
];

const IMAGE_EXTS: &[&str] = &["png", "jpg", "jpeg", "bmp", "webp", "gif"];
const PARTIAL_SAMPLE_BYTES: u64 = 64 * 1024;
const STREAM_FLUSH_THRESHOLD: usize = 24;

pub const PHASE_SCANNING: u8 = 1;
pub const PHASE_HASHING: u8 = 2;
pub const PHASE_DONE: u8 = 3;

#[derive(Default)]
pub struct CompareProgress {
    pub phase: AtomicU8,
    pub branches_total: AtomicUsize,
    pub branches_done: AtomicUsize,
    pub dirs_scanned: AtomicUsize,
    pub files_scanned: AtomicUsize,
    pub hash_total_files: AtomicUsize,
    pub hash_done_files: AtomicUsize,
    pub hash_total_bytes: AtomicU64,
    pub hash_done_bytes: AtomicU64,
    pub modified: AtomicUsize,
    pub only_left: AtomicUsize,
    pub only_right: AtomicUsize,
    pub binary_diff: AtomicUsize,
    pub identical: AtomicUsize,
    pub cancel: AtomicBool,
}

impl CompareProgress {
    pub fn reset(&self) {
        self.phase.store(PHASE_SCANNING, Ordering::Relaxed);
        self.branches_total.store(0, Ordering::Relaxed);
        self.branches_done.store(0, Ordering::Relaxed);
        self.dirs_scanned.store(0, Ordering::Relaxed);
        self.files_scanned.store(0, Ordering::Relaxed);
        self.hash_total_files.store(0, Ordering::Relaxed);
        self.hash_done_files.store(0, Ordering::Relaxed);
        self.hash_total_bytes.store(0, Ordering::Relaxed);
        self.hash_done_bytes.store(0, Ordering::Relaxed);
        self.modified.store(0, Ordering::Relaxed);
        self.only_left.store(0, Ordering::Relaxed);
        self.only_right.store(0, Ordering::Relaxed);
        self.binary_diff.store(0, Ordering::Relaxed);
        self.identical.store(0, Ordering::Relaxed);
        self.cancel.store(false, Ordering::Relaxed);
    }

    /// True 0.0..=1.0 progress across Pass 1 (tree discovery) and Pass 2 (XXH3 byte compare).
    pub fn percent_01(&self) -> f32 {
        match self.phase.load(Ordering::Relaxed) {
            PHASE_DONE => 1.0,
            PHASE_HASHING => {
                let tb = self.hash_total_bytes.load(Ordering::Relaxed);
                let db = self.hash_done_bytes.load(Ordering::Relaxed);
                let tf = self.hash_total_files.load(Ordering::Relaxed);
                let df = self.hash_done_files.load(Ordering::Relaxed);
                let sub = if tb > 0 {
                    (db as f64 / tb as f64).clamp(0.0, 1.0)
                } else if tf > 0 {
                    (df as f64 / tf as f64).clamp(0.0, 1.0)
                } else {
                    1.0
                };
                // Reserve 0..40% for Pass 1, 40..100% for Pass 2
                (0.40 + 0.60 * sub) as f32
            }
            PHASE_SCANNING => {
                let bt = self.branches_total.load(Ordering::Relaxed);
                let bd = self.branches_done.load(Ordering::Relaxed);
                if bt == 0 {
                    0.02
                } else {
                    (0.40 * (bd as f64 / bt as f64).clamp(0.0, 1.0)) as f32
                }
            }
            _ => 0.0,
        }
    }

    pub fn changed_total(&self) -> usize {
        self.modified.load(Ordering::Relaxed)
            + self.only_left.load(Ordering::Relaxed)
            + self.only_right.load(Ordering::Relaxed)
            + self.binary_diff.load(Ordering::Relaxed)
    }

    pub fn snapshot_stats(&self, elapsed_ms: u128) -> CompareStats {
        let modified = self.modified.load(Ordering::Relaxed);
        let only_left = self.only_left.load(Ordering::Relaxed);
        let only_right = self.only_right.load(Ordering::Relaxed);
        let binary_diff = self.binary_diff.load(Ordering::Relaxed);
        let identical = self.identical.load(Ordering::Relaxed);
        CompareStats {
            total: modified + only_left + only_right + binary_diff + identical,
            identical,
            modified,
            only_left,
            only_right,
            binary_diff,
            elapsed_ms,
            cancelled: self.cancel.load(Ordering::Relaxed),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CompareStatus {
    Identical,
    Modified,
    OnlyLeft,
    OnlyRight,
    BinaryDiff,
}

impl CompareStatus {
    pub fn is_changed(self) -> bool {
        self != CompareStatus::Identical
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompareEntry {
    pub rel_path: String,
    pub status: CompareStatus,
    pub left_size: Option<u64>,
    pub right_size: Option<u64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CompareStats {
    pub total: usize,
    pub identical: usize,
    pub modified: usize,
    pub only_left: usize,
    pub only_right: usize,
    pub binary_diff: usize,
    pub elapsed_ms: u128,
    pub cancelled: bool,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct CompareResult {
    pub entries: Vec<CompareEntry>,
    pub stats: CompareStats,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiffLineKind {
    Equal,
    Delete,
    Insert,
    HunkHeader,
}

#[derive(Debug, Clone, Serialize)]
pub struct DiffSegment {
    pub text: String,
    pub emphasized: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct DiffRow {
    pub left_no: Option<usize>,
    pub right_no: Option<usize>,
    pub left_text: String,
    pub right_text: String,
    pub left_kind: DiffLineKind,
    pub right_kind: DiffLineKind,
    pub left_segments: Vec<DiffSegment>,
    pub right_segments: Vec<DiffSegment>,
}

#[derive(Debug, Clone, Serialize)]
pub struct FileDiffResult {
    pub rel_path: String,
    /// Full file rows (with context toggle done cheaply or pre-collapsed hunks)
    pub full_rows: Vec<DiffRow>,
    /// Context-collapsed rows (like gitclone side-by-side hunk view, ±3 lines)
    pub hunk_rows: Vec<DiffRow>,
    pub unified: String,
    pub is_binary: bool,
    pub is_image: bool,
    pub note: Option<String>,
    pub left_size: Option<u64>,
    pub right_size: Option<u64>,
    pub added_lines: usize,
    pub removed_lines: usize,
    pub hunk_count: usize,
}

pub fn is_binary_ext(path: &str) -> bool {
    path.rsplit_once('.')
        .map(|(_, ext)| BINARY_EXTS.contains(&ext.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

pub fn is_image_ext(path: &str) -> bool {
    path.rsplit_once('.')
        .map(|(_, ext)| IMAGE_EXTS.contains(&ext.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let b = bytes as f64;
    if bytes < 1024 {
        format!("{bytes} B")
    } else if b < MB {
        format!("{:.1} KB", b / KB)
    } else if b < GB {
        format!("{:.2} MB", b / MB)
    } else {
        format!("{:.2} GB", b / GB)
    }
}


mod diff;
mod scanner;
pub use diff::*;
pub use scanner::*;
