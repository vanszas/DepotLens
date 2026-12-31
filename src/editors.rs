use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, Sense, Vec2};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

use crate::theme;
use crate::ui::icons::{self, Icon};

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EditorKind {
    VsCode,
    Cursor,
    Windsurf,
    Antigravity,
    Rider,
    VisualStudio,
    NotepadPlusPlus,
    Sublime,
    Zed,
}

#[derive(Debug, Clone)]
pub struct DetectedEditor {
    pub name: &'static str,
    pub kind: EditorKind,
    pub exe: PathBuf,
    pub supports_diff: bool,
}

static DETECTED: OnceLock<Vec<DetectedEditor>> = OnceLock::new();

pub fn detected_editors() -> &'static [DetectedEditor] {
    DETECTED.get_or_init(scan_installed_editors)
}

fn scan_installed_editors() -> Vec<DetectedEditor> {
    let mut found: Vec<DetectedEditor> = Vec::new();
    let mut add = |kind: EditorKind, name: &'static str, exe: PathBuf, supports_diff: bool| {
        if !exe.is_file() {
            return;
        }
        if let Some(existing) = found.iter_mut().find(|e| e.kind == kind) {
            let new_is_exe = exe
                .extension()
                .and_then(|x| x.to_str())
                .map(|x| x.eq_ignore_ascii_case("exe"))
                .unwrap_or(false);
            let old_is_exe = existing
                .exe
                .extension()
                .and_then(|x| x.to_str())
                .map(|x| x.eq_ignore_ascii_case("exe"))
                .unwrap_or(false);
            if new_is_exe && !old_is_exe {
                existing.exe = exe;
            }
            return;
        }
        found.push(DetectedEditor {
            name,
            kind,
            exe,
            supports_diff,
        });
    };

    if let Some(path_var) = std::env::var_os("PATH") {
        let candidates: &[(EditorKind, &str, &[&str], bool)] = &[
            (EditorKind::VsCode, "VS Code", &["Code.exe", "code.cmd"], true),
            (EditorKind::Cursor, "Cursor", &["Cursor.exe", "cursor.cmd"], true),
            (EditorKind::Windsurf, "Windsurf", &["Windsurf.exe", "windsurf.cmd"], true),
            (EditorKind::Antigravity, "Antigravity", &["Antigravity.exe", "antigravity.cmd"], true),
            (EditorKind::Rider, "Rider", &["rider64.exe", "rider.cmd"], true),
            (EditorKind::NotepadPlusPlus, "Notepad++", &["notepad++.exe"], false),
            (EditorKind::Sublime, "Sublime Text", &["subl.exe"], false),
            (EditorKind::Zed, "Zed", &["zed.exe"], false),
        ];
        for dir in std::env::split_paths(&path_var) {
            for (kind, name, names, supports_diff) in candidates {
                for bin in *names {
                    let p = dir.join(bin);
                    if p.is_file() {
                        add(*kind, name, p, *supports_diff);
                    }
                }
            }
        }
    }

    let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    let pf = std::env::var_os("ProgramFiles").map(PathBuf::from);

    if let Some(ref l) = local {
        add(EditorKind::VsCode, "VS Code", l.join("Programs/Microsoft VS Code/Code.exe"), true);
        add(EditorKind::Cursor, "Cursor", l.join("Programs/cursor/Cursor.exe"), true);
        add(EditorKind::Windsurf, "Windsurf", l.join("Programs/windsurf/Windsurf.exe"), true);
        add(EditorKind::Antigravity, "Antigravity", l.join("Programs/Antigravity/Antigravity.exe"), true);
        if let Ok(entries) = std::fs::read_dir(l.join("Programs")) {
            for e in entries.flatten() {
                let n = e.file_name().to_string_lossy().to_ascii_lowercase();
                if n.starts_with("rider") {
                    add(EditorKind::Rider, "Rider", e.path().join("bin/rider64.exe"), true);
                }
            }
        }
    }

    if let Some(ref p) = pf {
        add(EditorKind::VsCode, "VS Code", p.join("Microsoft VS Code/Code.exe"), true);
        add(EditorKind::NotepadPlusPlus, "Notepad++", p.join("Notepad++/notepad++.exe"), false);
        add(EditorKind::Sublime, "Sublime Text", p.join("Sublime Text/subl.exe"), false);
        for edition in ["Enterprise", "Professional", "Community"] {
            add(
                EditorKind::VisualStudio,
                "Visual Studio 2022",
                p.join(format!("Microsoft Visual Studio/2022/{edition}/Common7/IDE/devenv.exe")),
                true,
            );
        }
    }

    found
}

fn spawn_hidden(cmd: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let _ = cmd.spawn();
}

pub fn file_args(kind: EditorKind, path: &Path, line: Option<usize>) -> Vec<String> {
    let p = path.to_string_lossy().to_string();
    match (kind, line) {
        (
            EditorKind::VsCode | EditorKind::Cursor | EditorKind::Windsurf | EditorKind::Antigravity,
            Some(l),
        ) => vec!["--goto".into(), format!("{p}:{l}")],
        (EditorKind::Rider, Some(l)) => vec!["--line".into(), l.to_string(), p],
        (EditorKind::NotepadPlusPlus, Some(l)) => vec![format!("-n{l}"), p],
        (EditorKind::Sublime | EditorKind::Zed, Some(l)) => vec![format!("{p}:{l}")],
        _ => vec![p],
    }
}

pub fn diff_args(kind: EditorKind, left: &Path, right: &Path) -> Vec<String> {
    let l = left.to_string_lossy().to_string();
    let r = right.to_string_lossy().to_string();
    match kind {
        EditorKind::VsCode
        | EditorKind::Cursor
        | EditorKind::Windsurf
        | EditorKind::Antigravity => vec!["--diff".into(), l, r],
        EditorKind::Rider => vec!["diff".into(), l, r],
        EditorKind::VisualStudio => vec!["/Diff".into(), l, r],
        _ => vec![r],
    }
}

pub fn open_file(editor: &DetectedEditor, path: &Path, line: Option<usize>) {
    let mut cmd = Command::new(&editor.exe);
    cmd.args(file_args(editor.kind, path, line));
    spawn_hidden(&mut cmd);
}

pub fn open_diff(editor: &DetectedEditor, left: &Path, right: &Path) {
    let mut cmd = Command::new(&editor.exe);
    cmd.args(diff_args(editor.kind, left, right));
    spawn_hidden(&mut cmd);
}

pub fn open_default(path: &Path) {
    let mut cmd = Command::new("cmd");
    cmd.args(["/C", "start", "", &path.to_string_lossy()]);
    spawn_hidden(&mut cmd);
}

pub fn reveal_in_explorer(path: &Path) {
    let mut cmd = Command::new("explorer.exe");
    cmd.arg(format!("/select,{}", path.to_string_lossy()));
    spawn_hidden(&mut cmd);
}

pub fn paint_editor_logo(painter: &egui::Painter, rect: Rect, kind: EditorKind) {
    let (bg, fg, label) = match kind {
        EditorKind::VsCode => (Color32::from_rgb(0x00, 0x7A, 0xCC), Color32::WHITE, "VC"),
        EditorKind::Antigravity => (Color32::from_rgb(0x2B, 0x5C, 0xFF), Color32::from_rgb(0xAC, 0xD1, 0xFF), "AG"),
        EditorKind::VisualStudio => (Color32::from_rgb(0x86, 0x61, 0xC5), Color32::WHITE, "VS"),
        EditorKind::Cursor => (Color32::from_rgb(0x2A, 0x2F, 0x3A), Color32::WHITE, "C"),
        EditorKind::Windsurf => (Color32::from_rgb(0x09, 0xB6, 0xA2), Color32::WHITE, "W"),
        EditorKind::Rider => (Color32::from_rgb(0xDD, 0x12, 0x65), Color32::WHITE, "R"),
        EditorKind::NotepadPlusPlus => (Color32::from_rgb(0x4C, 0xAF, 0x50), Color32::WHITE, "N+"),
        EditorKind::Sublime => (Color32::from_rgb(0xFF, 0x98, 0x00), Color32::WHITE, "S"),
        EditorKind::Zed => (Color32::from_rgb(0x08, 0x4C, 0xCF), Color32::WHITE, "Z"),
    };
    painter.rect_filled(rect, CornerRadius::same(3), bg);
    painter.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        egui::FontId::monospace(if label.len() > 1 { 8.0 } else { 9.5 }),
        fg,
    );
}

fn logo_menu_button(
    ui: &mut egui::Ui,
    label: &str,
    draw_icon: impl FnOnce(&egui::Painter, Rect),
) -> bool {
    let w = ui.available_width().max(210.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 24.0), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        ui.painter().rect_filled(rect, CornerRadius::same(3), theme::BTN_HOVER);
    }
    let icon_rect = Rect::from_center_size(Pos2::new(rect.left() + 12.0, rect.center().y), Vec2::splat(16.0));
    draw_icon(ui.painter(), icon_rect);
    ui.painter().text(
        Pos2::new(rect.left() + 26.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        egui::FontId::proportional(12.0),
        theme::TEXT,
    );
    resp.clicked()
}

/// Crisp 1-click button showing the primary detected editor's brand logo.
pub fn primary_editor_button(
    ui: &mut egui::Ui,
    left: Option<&Path>,
    right: Option<&Path>,
) {
    let editors = detected_editors();
    let both_exist = left.map(|p| p.exists()).unwrap_or(false)
        && right.map(|p| p.exists()).unwrap_or(false);
    let picked = if both_exist {
        editors
            .iter()
            .find(|e| e.supports_diff)
            .or_else(|| editors.first())
    } else {
        editors.first()
    };
    let Some(ed) = picked else {
        return;
    };
    let use_diff = both_exist && ed.supports_diff;
    let tip = if use_diff {
        format!("Open Diff in {}", ed.name)
    } else {
        format!("Open in {}", ed.name)
    };
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    ui.painter().rect(
        rect,
        CornerRadius::same(4),
        if resp.hovered() {
            theme::BTN_HOVER
        } else {
            theme::SIDEBAR
        },
        egui::Stroke::new(1.0_f32, if resp.hovered() { theme::ACCENT } else { theme::BORDER }),
        egui::StrokeKind::Inside,
    );
    paint_editor_logo(ui.painter(), rect.shrink(2.0), ed.kind);
    if resp.on_hover_text(tip).clicked() {
        if use_diff {
            if let (Some(l), Some(r)) = (left, right) {
                open_diff(ed, l, r);
            }
        } else if let Some(target) = right
            .filter(|p| p.exists())
            .or_else(|| left.filter(|p| p.exists()))
        {
            open_file(ed, target, None);
        }
    }
}

/// Reusable right-click context menu with crisp brand logos for every detected editor.
pub fn show_file_context_menu(
    ui: &mut egui::Ui,
    left: Option<&Path>,
    right: Option<&Path>,
    rel_label: &str,
    line: Option<usize>,
) {
    ui.set_min_width(220.0);
    let editors = detected_editors();
    let primary_target = right
        .filter(|p| p.exists())
        .or_else(|| left.filter(|p| p.exists()));
    let both_exist = left.map(|p| p.exists()).unwrap_or(false)
        && right.map(|p| p.exists()).unwrap_or(false);

    if both_exist {
        if let (Some(l), Some(r)) = (left, right) {
            for ed in editors.iter().filter(|e| e.supports_diff) {
                let kind = ed.kind;
                if logo_menu_button(ui, &format!("Open Diff in {}", ed.name), |p, ir| {
                    paint_editor_logo(p, ir, kind);
                }) {
                    open_diff(ed, l, r);
                    ui.close_menu();
                }
            }
            ui.separator();
        }
    }

    if let Some(target) = primary_target {
        let suffix = line.map(|l| format!(":{l}")).unwrap_or_default();
        for ed in editors {
            let kind = ed.kind;
            if logo_menu_button(ui, &format!("Open in {}{}", ed.name, suffix), |p, ir| {
                paint_editor_logo(p, ir, kind);
            }) {
                open_file(ed, target, line);
                ui.close_menu();
            }
        }
        if both_exist {
            if let Some(l) = left {
                ui.menu_button("Open A in...", |ui| {
                    ui.set_min_width(180.0);
                    for ed in editors {
                        let kind = ed.kind;
                        if logo_menu_button(ui, ed.name, |p, ir| {
                            paint_editor_logo(p, ir, kind);
                        }) {
                            open_file(ed, l, line);
                            ui.close_menu();
                        }
                    }
                });
            }
        }
        ui.separator();
        if logo_menu_button(ui, "Open with System Default", |p, ir| {
            icons::paint(p, ir.shrink(1.5), Icon::OpenExt, theme::ACCENT);
        }) {
            open_default(target);
            ui.close_menu();
        }
        if logo_menu_button(ui, "Reveal in Explorer", |p, ir| {
            icons::paint(p, ir.shrink(1.0), Icon::Folder, Color32::from_rgb(0xF5, 0xB0, 0x41));
        }) {
            reveal_in_explorer(target);
            ui.close_menu();
        }
    }

    ui.separator();
    if logo_menu_button(ui, "Copy path", |p, ir| {
        icons::paint(p, ir.shrink(1.5), Icon::Copy, theme::MUTED);
    }) {
        ui.ctx().copy_text(rel_label.to_string());
        ui.close_menu();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn editor_detection_and_args_work() {
        let _ = detected_editors();
        let a = Path::new("C:/a.cpp");
        let b = Path::new("C:/b.cpp");
        assert_eq!(
            file_args(EditorKind::VsCode, a, Some(42)),
            vec!["--goto", "C:/a.cpp:42"]
        );
        assert_eq!(
            diff_args(EditorKind::VsCode, a, b),
            vec!["--diff", "C:/a.cpp", "C:/b.cpp"]
        );
        assert_eq!(
            diff_args(EditorKind::VisualStudio, a, b),
            vec!["/Diff", "C:/a.cpp", "C:/b.cpp"]
        );
    }
}
