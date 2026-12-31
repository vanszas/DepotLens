use serde_json::{Value, json};
use std::io::{self, BufRead, Write};
use std::path::Path;

use crate::compare::{self, CompareStatus};
use crate::vcs_p4::{self, P4Config};

pub const PROTOCOL_VERSION: &str = "2024-11-05";

pub struct ToolSpec {
    pub name: &'static str,
    pub description: &'static str,
}

pub const TOOL_LIST: &[ToolSpec] = &[
    ToolSpec {
        name: "versioning_detect_workspace",
        description: "Check whether a directory exists and contains Perforce markers (.p4config / .p4ignore).",
    },
    ToolSpec {
        name: "versioning_compare_projects",
        description: "Fast Win32 lockstep parallel comparison of two project directories. Returns stats and matching changed/filtered files.",
    },
    ToolSpec {
        name: "versioning_list_changed_folders",
        description: "Return per-folder aggregated delta counts (modified, only_left, only_right, binary_diff) between two projects.",
    },
    ToolSpec {
        name: "versioning_diff_file",
        description: "Compute unified and hunk-collapsed paired side-by-side code diff for a single relative file path between Project A and Project B.",
    },
    ToolSpec {
        name: "versioning_p4_info",
        description: "Run read-only `p4 info` for a workspace with optional P4PORT/P4USER/P4CLIENT overrides.",
    },
    ToolSpec {
        name: "versioning_p4_opened",
        description: "Run read-only `p4 opened` and return structured opened files.",
    },
    ToolSpec {
        name: "versioning_p4_status",
        description: "Run read-only `p4 status` reconcile preview.",
    },
    ToolSpec {
        name: "versioning_p4_changes",
        description: "Run read-only `p4 changes -m <limit> -l` and return structured changelists.",
    },
    ToolSpec {
        name: "versioning_p4_describe",
        description: "Run read-only `p4 describe -s <cl>` for a specific changelist number.",
    },
    ToolSpec {
        name: "versioning_p4_diff",
        description: "Run read-only `p4 diff -du <file>` against depot head revision.",
    },
    ToolSpec {
        name: "versioning_p4_fstat",
        description: "Run read-only `p4 fstat -Oa <file>` returning have/head revisions, CL, and active/locked teammates.",
    },
    ToolSpec {
        name: "versioning_p4_filelog",
        description: "Run read-only `p4 filelog -l -m <limit> <file>` returning file revision history.",
    },
    ToolSpec {
        name: "versioning_p4_opened_all",
        description: "Run read-only `p4 opened -a` and `p4 clients -S <stream>` to list active teammates and workspaces.",
    },
    ToolSpec {
        name: "versioning_p4_annotate",
        description: "Run read-only `p4 annotate -u -c -q <file>` returning per-line blame.",
    },
    ToolSpec {
        name: "versioning_p4_prepare_submit",
        description: "Prepare an AI-assisted P4 commit/submit request with conflict & upload-guard checks, batch plan, and pop up the Review Modal in the running GUI for user confirmation.",
    },
    ToolSpec {
        name: "versioning_p4_read_console_log",
        description: "Read the latest realtime lines from the app's Live Console Log (%APPDATA%\\Versioning\\live_console.log).",
    },
];

fn tool_schemas() -> Value {
    let p4_props = |extra: serde_json::Map<String, Value>| {
        let mut m = serde_json::Map::new();
        m.insert(
            "workspace_dir".into(),
            json!({ "type": "string", "description": "Optional local Perforce workspace directory." }),
        );
        m.insert(
            "port".into(),
            json!({ "type": "string", "description": "Optional P4PORT override." }),
        );
        m.insert(
            "user".into(),
            json!({ "type": "string", "description": "Optional P4USER override." }),
        );
        m.insert(
            "client".into(),
            json!({ "type": "string", "description": "Optional P4CLIENT override." }),
        );
        for (k, v) in extra {
            m.insert(k, v);
        }
        Value::Object(m)
    };

    let mut describe_extra = serde_json::Map::new();
    describe_extra.insert(
        "changelist".into(),
        json!({ "type": "string", "description": "Perforce changelist number." }),
    );
    let mut diff_extra = serde_json::Map::new();
    diff_extra.insert(
        "file_path".into(),
        json!({ "type": "string", "description": "Depot or local file path." }),
    );
    let mut changes_extra = serde_json::Map::new();
    changes_extra.insert(
        "limit".into(),
        json!({ "type": "integer", "description": "Max changelists to return (default 40)." }),
    );
    let mut fstat_extra = serde_json::Map::new();
    fstat_extra.insert(
        "file_path".into(),
        json!({ "type": "string", "description": "Depot or local file path." }),
    );
    let mut filelog_extra = serde_json::Map::new();
    filelog_extra.insert(
        "file_path".into(),
        json!({ "type": "string", "description": "Depot or local file path." }),
    );
    filelog_extra.insert(
        "limit".into(),
        json!({ "type": "integer", "description": "Max revisions to return (default 30)." }),
    );
    let mut opened_all_extra = serde_json::Map::new();
    opened_all_extra.insert(
        "stream".into(),
        json!({ "type": "string", "description": "Optional stream or depot prefix (e.g. //UE5/Main)." }),
    );
    let mut annotate_extra = serde_json::Map::new();
    annotate_extra.insert(
        "file_path".into(),
        json!({ "type": "string", "description": "Depot or local file path." }),
    );

    json!([
        {
            "name": "versioning_detect_workspace",
            "description": TOOL_LIST[0].description,
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": { "type": "string", "description": "Directory path to inspect." }
                },
                "required": ["path"]
            }
        },
        {
            "name": "versioning_compare_projects",
            "description": TOOL_LIST[1].description,
            "inputSchema": {
                "type": "object",
                "properties": {
                    "left_path": { "type": "string", "description": "Project A (base) directory." },
                    "right_path": { "type": "string", "description": "Project B (target) directory." },
                    "ignore_noise": { "type": "boolean", "description": "Skip Intermediate, Binaries, Saved, target, node_modules, etc. (default true)." },
                    "verify_hash": { "type": "boolean", "description": "Also verify SHA-256 when size and timestamp match (default false)." },
                    "filter": { "type": "string", "enum": ["changed", "all", "modified", "only_left", "only_right", "binary"], "description": "Default: changed." },
                    "search": { "type": "string", "description": "Optional case-insensitive path substring filter." },
                    "limit": { "type": "integer", "description": "Maximum entries returned (default 500)." }
                },
                "required": ["left_path", "right_path"]
            }
        },
        {
            "name": "versioning_list_changed_folders",
            "description": TOOL_LIST[2].description,
            "inputSchema": {
                "type": "object",
                "properties": {
                    "left_path": { "type": "string", "description": "Project A (base) directory." },
                    "right_path": { "type": "string", "description": "Project B (target) directory." },
                    "ignore_noise": { "type": "boolean", "description": "Skip build/noise dirs (default true)." },
                    "verify_hash": { "type": "boolean", "description": "Verify SHA-256 (default false)." },
                    "limit": { "type": "integer", "description": "Max folders returned (default 200)." }
                },
                "required": ["left_path", "right_path"]
            }
        },
        {
            "name": "versioning_diff_file",
            "description": TOOL_LIST[3].description,
            "inputSchema": {
                "type": "object",
                "properties": {
                    "left_path": { "type": "string", "description": "Project A (base) directory." },
                    "right_path": { "type": "string", "description": "Project B (target) directory." },
                    "rel_path": { "type": "string", "description": "Relative file path inside both projects." },
                    "context_lines": { "type": "integer", "description": "Context lines around changes (default 3)." }
                },
                "required": ["left_path", "right_path", "rel_path"]
            }
        },
        {
            "name": "versioning_p4_info",
            "description": TOOL_LIST[4].description,
            "inputSchema": { "type": "object", "properties": p4_props(serde_json::Map::new()) }
        },
        {
            "name": "versioning_p4_opened",
            "description": TOOL_LIST[5].description,
            "inputSchema": { "type": "object", "properties": p4_props(serde_json::Map::new()) }
        },
        {
            "name": "versioning_p4_status",
            "description": TOOL_LIST[6].description,
            "inputSchema": { "type": "object", "properties": p4_props(serde_json::Map::new()) }
        },
        {
            "name": "versioning_p4_changes",
            "description": TOOL_LIST[7].description,
            "inputSchema": { "type": "object", "properties": p4_props(changes_extra) }
        },
        {
            "name": "versioning_p4_describe",
            "description": TOOL_LIST[8].description,
            "inputSchema": {
                "type": "object",
                "properties": p4_props(describe_extra),
                "required": ["changelist"]
            }
        },
        {
            "name": "versioning_p4_diff",
            "description": TOOL_LIST[9].description,
            "inputSchema": {
                "type": "object",
                "properties": p4_props(diff_extra),
                "required": ["file_path"]
            }
        },
        {
            "name": "versioning_p4_fstat",
            "description": TOOL_LIST[10].description,
            "inputSchema": {
                "type": "object",
                "properties": p4_props(fstat_extra),
                "required": ["file_path"]
            }
        },
        {
            "name": "versioning_p4_filelog",
            "description": TOOL_LIST[11].description,
            "inputSchema": {
                "type": "object",
                "properties": p4_props(filelog_extra),
                "required": ["file_path"]
            }
        },
        {
            "name": "versioning_p4_opened_all",
            "description": TOOL_LIST[12].description,
            "inputSchema": {
                "type": "object",
                "properties": p4_props(opened_all_extra)
            }
        },
        {
            "name": "versioning_p4_annotate",
            "description": TOOL_LIST[13].description,
            "inputSchema": {
                "type": "object",
                "properties": p4_props(annotate_extra),
                "required": ["file_path"]
            }
        },
        {
            "name": "versioning_p4_prepare_submit",
            "description": TOOL_LIST[14].description,
            "inputSchema": {
                "type": "object",
                "properties": p4_props({
                    let mut m = serde_json::Map::new();
                    m.insert("description".into(), json!({ "type": "string", "description": "Commit/changelist description prepared by AI." }));
                    m.insert("files".into(), json!({ "type": "array", "items": { "type": "string" }, "description": "Optional list of depot paths to pre-select (empty = all safe opened files)." }));
                    m.insert("batch_size".into(), json!({ "type": "integer", "description": "Max files per batch (default 100)." }));
                    m.insert("auto_batch".into(), json!({ "type": "boolean", "description": "Enable auto-batch upload (default true)." }));
                    m.insert("ai_note".into(), json!({ "type": "string", "description": "Optional explanation/warning shown in the GUI review banner." }));
                    m
                }),
                "required": ["description"]
            }
        },
        {
            "name": "versioning_p4_read_console_log",
            "description": TOOL_LIST[15].description,
            "inputSchema": {
                "type": "object",
                "properties": {
                    "tail": { "type": "integer", "description": "Number of latest log lines to return (default 80)." }
                }
            }
        }
    ])
}

fn p4_cfg(args: &Value) -> P4Config {
    P4Config {
        workspace_dir: args
            .get("workspace_dir")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        port: args
            .get("port")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        user: args
            .get("user")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        client: args
            .get("client")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
    }
}

fn call_tool(name: &str, args: &Value) -> Result<Value, String> {
    match name {
        "versioning_detect_workspace" => {
            let p_str = args
                .get("path")
                .and_then(Value::as_str)
                .ok_or("Missing required argument: path")?;
            let p = Path::new(p_str.trim());
            Ok(json!({
                "path": p_str,
                "exists": p.is_dir(),
                "has_p4_marker": p.is_dir() && vcs_p4::has_p4_marker(p),
            }))
        }
        "versioning_compare_projects" => {
            let left = args
                .get("left_path")
                .and_then(Value::as_str)
                .ok_or("Missing required argument: left_path")?;
            let right = args
                .get("right_path")
                .and_then(Value::as_str)
                .ok_or("Missing required argument: right_path")?;
            let ignore_noise = args
                .get("ignore_noise")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            let verify_hash = args
                .get("verify_hash")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let filter = args
                .get("filter")
                .and_then(Value::as_str)
                .unwrap_or("changed");
            let search = args
                .get("search")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_ascii_lowercase();
            let limit = args.get("limit").and_then(Value::as_u64).unwrap_or(500) as usize;

            let include_identical = filter == "all";
            let res = compare::compare_projects(left, right, ignore_noise, verify_hash, include_identical);
            if let Some(err) = res.error {
                return Err(err);
            }

            let filtered: Vec<_> = res
                .entries
                .into_iter()
                .filter(|e| {
                    let ok = match filter {
                        "all" => true,
                        "modified" => e.status == CompareStatus::Modified,
                        "only_left" => e.status == CompareStatus::OnlyLeft,
                        "only_right" => e.status == CompareStatus::OnlyRight,
                        "binary" => e.status == CompareStatus::BinaryDiff,
                        _ => e.status.is_changed(),
                    };
                    ok && (search.is_empty() || e.rel_path.to_ascii_lowercase().contains(&search))
                })
                .collect();
            let total_matching = filtered.len();
            let entries: Vec<_> = filtered.into_iter().take(limit).collect();

            Ok(json!({
                "stats": res.stats,
                "total_matching": total_matching,
                "truncated": total_matching > entries.len(),
                "entries": entries,
            }))
        }
        "versioning_list_changed_folders" => {
            let left = args
                .get("left_path")
                .and_then(Value::as_str)
                .ok_or("Missing required argument: left_path")?;
            let right = args
                .get("right_path")
                .and_then(Value::as_str)
                .ok_or("Missing required argument: right_path")?;
            let ignore_noise = args
                .get("ignore_noise")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            let verify_hash = args
                .get("verify_hash")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let limit = args.get("limit").and_then(Value::as_u64).unwrap_or(200) as usize;

            let res = compare::compare_projects(left, right, ignore_noise, verify_hash, false);
            if let Some(err) = res.error {
                return Err(err);
            }
            let all_folders = compare::summarize_changed_folders(&res.entries);
            let total_folders = all_folders.len();
            let folders: Vec<_> = all_folders.into_iter().take(limit).collect();

            Ok(json!({
                "stats": res.stats,
                "total_changed_folders": total_folders,
                "folders": folders,
            }))
        }
        "versioning_diff_file" => {
            let left = args
                .get("left_path")
                .and_then(Value::as_str)
                .ok_or("Missing required argument: left_path")?;
            let right = args
                .get("right_path")
                .and_then(Value::as_str)
                .ok_or("Missing required argument: right_path")?;
            let rel = args
                .get("rel_path")
                .and_then(Value::as_str)
                .ok_or("Missing required argument: rel_path")?;
            let ctx = args
                .get("context_lines")
                .and_then(Value::as_u64)
                .unwrap_or(3) as usize;
            let d = compare::diff_files(left, right, rel, ctx);
            Ok(json!({
                "rel_path": d.rel_path,
                "is_binary": d.is_binary,
                "note": d.note,
                "left_size": d.left_size,
                "right_size": d.right_size,
                "added_lines": d.added_lines,
                "removed_lines": d.removed_lines,
                "hunk_count": d.hunk_count,
                "unified": d.unified,
            }))
        }
        "versioning_p4_info" => {
            let snap = vcs_p4::read_snapshot(&p4_cfg(args));
            if let Some(err) = snap.error {
                return Err(err);
            }
            Ok(json!({ "info": snap.info }))
        }
        "versioning_p4_opened" => {
            let snap = vcs_p4::read_snapshot(&p4_cfg(args));
            if let Some(err) = snap.error {
                return Err(err);
            }
            Ok(json!({
                "count": snap.opened.len(),
                "opened": snap.opened.iter().map(|f| json!({
                    "depot_path": f.depot_path,
                    "action": f.action,
                    "change": f.change,
                    "file_type": f.file_type,
                })).collect::<Vec<_>>(),
            }))
        }
        "versioning_p4_status" => {
            let lines = vcs_p4::read_status_lines(&p4_cfg(args))?;
            Ok(json!({
                "count": lines.len(),
                "status_lines": lines,
            }))
        }
        "versioning_p4_changes" => {
            let snap = vcs_p4::read_snapshot(&p4_cfg(args));
            if let Some(err) = snap.error {
                return Err(err);
            }
            let limit = args.get("limit").and_then(Value::as_u64).unwrap_or(40) as usize;
            let list: Vec<_> = snap
                .changes
                .iter()
                .take(limit)
                .map(|c| {
                    json!({
                        "number": c.number,
                        "date": c.date,
                        "user_client": c.user_client,
                        "status": c.status,
                        "description": c.description,
                    })
                })
                .collect();
            Ok(json!({ "count": list.len(), "changes": list }))
        }
        "versioning_p4_describe" => {
            let cl = args
                .get("changelist")
                .and_then(Value::as_str)
                .ok_or("Missing required argument: changelist")?;
            let text = vcs_p4::read_changelist_detail(&p4_cfg(args), cl);
            Ok(json!({ "changelist": cl, "describe": text }))
        }
        "versioning_p4_diff" => {
            let file_path = args
                .get("file_path")
                .and_then(Value::as_str)
                .ok_or("Missing required argument: file_path")?;
            let text = vcs_p4::read_file_diff(&p4_cfg(args), file_path);
            Ok(json!({ "file_path": file_path, "diff": text }))
        }
        "versioning_p4_fstat" => {
            let file_path = args
                .get("file_path")
                .and_then(Value::as_str)
                .ok_or("Missing required argument: file_path")?;
            let m = vcs_p4::read_file_meta(&p4_cfg(args), file_path)?;
            Ok(json!({
                "depot_path": m.depot_path,
                "have_rev": m.have_rev,
                "head_rev": m.head_rev,
                "head_action": m.head_action,
                "head_change": m.head_change,
                "action": m.action,
                "other_open": m.other_open,
                "other_lock": m.other_lock,
            }))
        }
        "versioning_p4_filelog" => {
            let file_path = args
                .get("file_path")
                .and_then(Value::as_str)
                .ok_or("Missing required argument: file_path")?;
            let limit = args.get("limit").and_then(Value::as_u64).unwrap_or(30) as usize;
            let logs = vcs_p4::read_file_history(&p4_cfg(args), file_path, limit)?;
            Ok(json!({
                "count": logs.len(),
                "entries": logs.iter().map(|e| json!({
                    "rev": e.rev,
                    "change": e.change,
                    "action": e.action,
                    "date": e.date,
                    "user_client": e.user_client,
                    "description": e.description,
                })).collect::<Vec<_>>(),
            }))
        }
        "versioning_p4_opened_all" => {
            let stream = args.get("stream").and_then(Value::as_str).unwrap_or("");
            let (opened, clients, err) = vcs_p4::read_team_activity(&p4_cfg(args), stream);
            if let Some(e) = err {
                if opened.is_empty() && clients.is_empty() {
                    return Err(e);
                }
            }
            Ok(json!({
                "opened_count": opened.len(),
                "opened": opened.iter().map(|o| json!({
                    "depot_path": o.depot_path,
                    "rev": o.rev,
                    "action": o.action,
                    "change": o.change,
                    "user_client": o.user_client,
                    "locked": o.locked,
                })).collect::<Vec<_>>(),
                "clients": clients.iter().map(|c| json!({
                    "client": c.client,
                    "updated": c.updated,
                    "root": c.root,
                })).collect::<Vec<_>>(),
            }))
        }
        "versioning_p4_annotate" => {
            let file_path = args
                .get("file_path")
                .and_then(Value::as_str)
                .ok_or("Missing required argument: file_path")?;
            let lines = vcs_p4::read_file_annotate(&p4_cfg(args), file_path)?;
            Ok(json!({
                "count": lines.len(),
                "lines": lines.iter().map(|l| json!({
                    "line_no": l.line_no,
                    "change": l.change,
                    "user": l.user,
                    "text": l.text,
                })).collect::<Vec<_>>(),
            }))
        }
        "versioning_p4_prepare_submit" => {
            let description = args
                .get("description")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or("Missing required argument: description")?;
            let cfg = p4_cfg(args);
            let ws_root = Path::new(cfg.workspace_dir.trim());
            let snap = vcs_p4::read_snapshot(&cfg);
            let guards = vcs_p4::inspect_opened_upload_guards(ws_root, &snap.opened);
            let conflicts = vcs_p4::preview_resolve(&cfg, "").unwrap_or_default();
            let real_conflicts: Vec<String> = conflicts
                .into_iter()
                .filter(|l| {
                    let t = l.trim();
                    !t.is_empty() && !t.to_ascii_lowercase().contains("no file(s) to resolve")
                })
                .collect();
            let req_files: Vec<String> = args
                .get("files")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(Value::as_str)
                        .map(|s| s.to_string())
                        .collect()
                })
                .unwrap_or_default();
            let batch_size = args
                .get("batch_size")
                .and_then(Value::as_u64)
                .unwrap_or(100)
                .clamp(10, 1000) as usize;
            let auto_batch = args
                .get("auto_batch")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            let ai_note = args
                .get("ai_note")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();

            let blocked_files: Vec<String> = guards
                .iter()
                .filter(|g| g.level == vcs_p4::UploadGuardLevel::HardBlock)
                .map(|g| g.depot_path.clone())
                .collect();
            let large_files: Vec<String> = guards
                .iter()
                .filter(|g| g.level == vcs_p4::UploadGuardLevel::WarnLarge)
                .map(|g| g.depot_path.clone())
                .collect();
            let safe_items: Vec<&vcs_p4::UploadGuardItem> = guards
                .iter()
                .filter(|g| g.level != vcs_p4::UploadGuardLevel::HardBlock)
                .filter(|g| req_files.is_empty() || req_files.contains(&g.depot_path))
                .collect();
            let total_bytes: u64 = safe_items.iter().map(|g| g.size_bytes).sum();
            let planned_batches = if auto_batch {
                vcs_p4::plan_upload_batches(&safe_items, batch_size, 250 * 1024 * 1024).len()
            } else if safe_items.is_empty() {
                0
            } else {
                1
            };

            let req = crate::app::AiSubmitRequest {
                id: format!(
                    "ai-{}",
                    std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_secs())
                        .unwrap_or(0)
                ),
                description: description.to_string(),
                files: req_files,
                batch_size,
                auto_batch,
                ai_note,
            };
            if let Some(path) = crate::app::ai_submit_request_path() {
                if let Some(parent) = path.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                let body = serde_json::to_string_pretty(&req)
                    .map_err(|e| format!("Serialize error: {e}"))?;
                std::fs::write(&path, body).map_err(|e| format!("Write IPC failed: {e}"))?;
            }
            Ok(json!({
                "status": "awaiting_user_review_in_gui",
                "opened_count": guards.len(),
                "safe_count": safe_items.len(),
                "blocked_files": blocked_files,
                "large_files": large_files,
                "conflicts": real_conflicts,
                "planned_batches": planned_batches,
                "total_bytes": total_bytes,
                "total_size_human": vcs_p4::format_size_bytes(total_bytes),
                "message": "Review Pop-Up Modal queued for the running GUI. Confirm upload in the app and monitor realtime progress via versioning_p4_read_console_log."
            }))
        }
        "versioning_p4_read_console_log" => {
            let tail = args
                .get("tail")
                .and_then(Value::as_u64)
                .unwrap_or(80)
                .clamp(1, 500) as usize;
            let Some(path) = crate::app::live_console_log_path() else {
                return Ok(json!({ "lines": [], "total_lines": 0 }));
            };
            let content = std::fs::read_to_string(&path).unwrap_or_default();
            let all: Vec<&str> = content.lines().collect();
            let total = all.len();
            let start = total.saturating_sub(tail);
            Ok(json!({
                "total_lines": total,
                "lines": all[start..].iter().map(|s| (*s).to_string()).collect::<Vec<_>>(),
            }))
        }
        _ => Err(format!("Unknown tool: {name}")),
    }
}

pub fn handle_rpc(req: &Value) -> Option<Value> {
    let id = req.get("id").cloned();
    let method = req.get("method").and_then(Value::as_str).unwrap_or("");
    let params = req.get("params").cloned().unwrap_or_else(|| json!({}));

    // Notifications have no id — do not respond.
    if id.is_none() || method.starts_with("notifications/") {
        return None;
    }
    let id = id.unwrap();

    let result = match method {
        "initialize" => Ok(json!({
            "protocolVersion": PROTOCOL_VERSION,
            "capabilities": { "tools": {} },
            "serverInfo": {
                "name": "versioning",
                "version": env!("CARGO_PKG_VERSION"),
            }
        })),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({ "tools": tool_schemas() })),
        "tools/call" => {
            let tool_name = params.get("name").and_then(Value::as_str).unwrap_or("");
            let args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
            match call_tool(tool_name, &args) {
                Ok(payload) => Ok(json!({
                    "content": [{
                        "type": "text",
                        "text": serde_json::to_string_pretty(&payload).unwrap_or_else(|_| payload.to_string())
                    }],
                    "isError": false
                })),
                Err(msg) => Ok(json!({
                    "content": [{
                        "type": "text",
                        "text": msg
                    }],
                    "isError": true
                })),
            }
        }
        other => Err(json!({
            "code": -32601,
            "message": format!("Method not found: {other}")
        })),
    };

    Some(match result {
        Ok(res) => json!({ "jsonrpc": "2.0", "id": id, "result": res }),
        Err(err) => json!({ "jsonrpc": "2.0", "id": id, "error": err }),
    })
}

pub fn run_stdio_server() -> io::Result<()> {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut out = stdout.lock();

    for line in stdin.lock().lines() {
        let line = line?;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let resp = match serde_json::from_str::<Value>(trimmed) {
            Ok(req) => handle_rpc(&req),
            Err(e) => Some(json!({
                "jsonrpc": "2.0",
                "id": Value::Null,
                "error": { "code": -32700, "message": format!("Parse error: {e}") }
            })),
        };
        if let Some(r) = resp {
            serde_json::to_writer(&mut out, &r).map_err(io::Error::other)?;
            out.write_all(b"\n")?;
            out.flush()?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mcp_initialize_and_list_tools() {
        let init = handle_rpc(&json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {}
        }))
        .unwrap();
        assert_eq!(init["result"]["serverInfo"]["name"], "versioning");

        let list = handle_rpc(&json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "tools/list"
        }))
        .unwrap();
        let tools = list["result"]["tools"].as_array().unwrap();
        assert_eq!(tools.len(), TOOL_LIST.len());
    }
}
