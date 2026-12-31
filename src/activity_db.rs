use rusqlite::{params, Connection};
use std::path::PathBuf;
use std::sync::mpsc;
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_ROWS: i64 = 50_000;
const MAX_DIFF_BYTES: usize = 64 * 1024;

#[derive(Debug, Clone)]
pub struct EditLogRow {
    pub id: i64,
    pub ts: i64,
    pub date_str: String,
    pub time_str: String,
    pub project_root: String,
    pub rel_path: String,
    pub action: String,
    pub source: String,
    pub user_name: String,
    pub size_bytes: u64,
    pub summary: String,
    pub has_diff: bool,
}

#[derive(Debug, Clone)]
pub struct EditLogQuery {
    pub project_root: Option<String>,
    pub day_filter: String,
    pub time_filter: String,
    pub action_filter: String,
    pub search: String,
    pub asc: bool,
    pub limit: usize,
}

struct WriteJob {
    project_root: String,
    rel_path: String,
    action: String,
    source: String,
    user_name: String,
    size_bytes: u64,
    summary: String,
    diff_text: Option<String>,
}

static WRITER_TX: OnceLock<mpsc::Sender<WriteJob>> = OnceLock::new();

pub fn db_path() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|d| PathBuf::from(d).join("DepotLens").join("activity.db"))
}

fn open_db() -> Result<Connection, String> {
    let p = db_path().ok_or_else(|| "APPDATA is not set".to_string())?;
    if let Some(parent) = p.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let conn = Connection::open(p).map_err(|e| format!("SQLite open error: {e}"))?;
    init_schema(&conn)?;
    Ok(conn)
}

fn init_schema(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(
        "PRAGMA journal_mode = WAL;
         PRAGMA synchronous = NORMAL;
         PRAGMA temp_store = MEMORY;
         CREATE TABLE IF NOT EXISTS edit_logs (
             id INTEGER PRIMARY KEY AUTOINCREMENT,
             ts INTEGER NOT NULL,
             date_str TEXT NOT NULL,
             time_str TEXT NOT NULL,
             hour INTEGER NOT NULL,
             project_root TEXT NOT NULL,
             rel_path TEXT NOT NULL,
             action TEXT NOT NULL,
             source TEXT NOT NULL,
             user_name TEXT NOT NULL DEFAULT '',
             size_bytes INTEGER NOT NULL DEFAULT 0,
             summary TEXT NOT NULL DEFAULT '',
             diff_text TEXT
         );
         CREATE INDEX IF NOT EXISTS idx_edit_logs_proj_ts ON edit_logs(project_root, ts DESC);
         CREATE INDEX IF NOT EXISTS idx_edit_logs_date_ts ON edit_logs(date_str, ts DESC);",
    )
    .map_err(|e| format!("SQLite schema error: {e}"))?;
    let _ = conn.execute(
        "ALTER TABLE edit_logs ADD COLUMN user_name TEXT NOT NULL DEFAULT ''",
        [],
    );
    Ok(())
}

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Howard Hinnant civil-from-days algorithm (returns year, month 1..12, day 1..31).
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = if m <= 2 { y + 1 } else { y };
    (y, m, d)
}

fn format_local_parts(ts: i64) -> (String, String, i64) {
    // UTC+7 default local display offset (no chrono dependency needed).
    let local_ts = ts + 7 * 3600;
    let days = local_ts.div_euclid(86_400);
    let secs = local_ts.rem_euclid(86_400);
    let (y, m, d) = civil_from_days(days);
    let h = secs / 3600;
    let min = (secs % 3600) / 60;
    let s = secs % 60;
    (
        format!("{y:04}-{m:02}-{d:02}"),
        format!("{h:02}:{min:02}:{s:02}"),
        h,
    )
}

fn date_for_days_ago(days_ago: i64) -> String {
    let ts = unix_now() - days_ago * 86_400;
    format_local_parts(ts).0
}

fn writer_tx() -> &'static mpsc::Sender<WriteJob> {
    WRITER_TX.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<WriteJob>();
        std::thread::spawn(move || {
            let Ok(conn) = open_db() else {
                return;
            };
            let mut writes_since_prune = 0u32;
            while let Ok(job) = rx.recv() {
                let ts = unix_now();
                let _ = insert_job(&conn, ts, job);
                writes_since_prune = writes_since_prune.wrapping_add(1);
                if writes_since_prune >= 200 {
                    writes_since_prune = 0;
                    let _ = conn.execute(
                        "DELETE FROM edit_logs WHERE id NOT IN (SELECT id FROM edit_logs ORDER BY id DESC LIMIT ?1)",
                        params![MAX_ROWS],
                    );
                }
            }
        });
        tx
    })
}

pub fn normalize_project_root(raw: &str) -> String {
    let mut s = raw.trim().replace('\\', "/");
    while s.ends_with('/') {
        s.pop();
    }
    let bytes = s.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        let up = bytes[0].to_ascii_uppercase() as char;
        s = format!("{up}{}", &s[1..]);
    }
    s
}

fn insert_job(conn: &Connection, ts: i64, job: WriteJob) -> Result<(), String> {
    let (date_str, time_str, hour) = format_local_parts(ts);
    let proj = normalize_project_root(&job.project_root);
    let rel = job.rel_path.replace('\\', "/");
    let diff = job.diff_text.map(|mut d| {
        if d.len() > MAX_DIFF_BYTES {
            d.truncate(MAX_DIFF_BYTES);
            d.push_str("\n... [diff truncated at 64 KB]");
        }
        d
    });
    if diff.is_none() {
        let existing: Result<i64, _> = conn.query_row(
            "SELECT id FROM edit_logs
             WHERE LOWER(project_root) = LOWER(?1)
               AND LOWER(rel_path) = LOWER(?2)
               AND action = ?3
               AND size_bytes = ?4
               AND summary = ?5
               AND ts >= ?6
             ORDER BY id DESC LIMIT 1",
            params![proj, rel, job.action, job.size_bytes as i64, job.summary, ts - 60],
            |r| r.get(0),
        );
        if let Ok(id) = existing {
            conn.execute(
                "UPDATE edit_logs SET ts = ?1, date_str = ?2, time_str = ?3, hour = ?4 WHERE id = ?5",
                params![ts, date_str, time_str, hour, id],
            )
            .map_err(|e| format!("SQLite dedup update error: {e}"))?;
            return Ok(());
        }
    }
    conn.execute(
        "INSERT INTO edit_logs (ts, date_str, time_str, hour, project_root, rel_path, action, source, user_name, size_bytes, summary, diff_text)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
        params![
            ts,
            date_str,
            time_str,
            hour,
            proj,
            rel,
            job.action,
            job.source,
            job.user_name,
            job.size_bytes as i64,
            job.summary,
            diff,
        ],
    )
    .map_err(|e| format!("SQLite insert error: {e}"))?;
    Ok(())
}

pub fn record_edit_async(
    project_root: String,
    rel_path: String,
    action: &str,
    source: &str,
    user_name: String,
    size_bytes: u64,
    summary: String,
    diff_text: Option<String>,
) {
    let resolved_user = if user_name.trim().is_empty() {
        std::env::var("USERNAME").unwrap_or_else(|_| "local".to_string())
    } else {
        user_name.trim().to_string()
    };
    let _ = writer_tx().send(WriteJob {
        project_root,
        rel_path,
        action: action.to_string(),
        source: source.to_string(),
        user_name: resolved_user,
        size_bytes,
        summary,
        diff_text,
    });
}

fn query_conn(conn: &Connection, q: &EditLogQuery) -> Result<(Vec<EditLogRow>, Vec<String>), String> {
    let mut clauses: Vec<String> = Vec::new();
    let mut values: Vec<rusqlite::types::Value> = Vec::new();

    if let Some(ref proj) = q.project_root {
        let p = normalize_project_root(proj);
        if !p.is_empty() {
            clauses.push("LOWER(project_root) = LOWER(?)".to_string());
            values.push(rusqlite::types::Value::Text(p));
        }
    }

    match q.day_filter.as_str() {
        "" | "All Days" => {}
        "Today" => {
            clauses.push("date_str = ?".to_string());
            values.push(rusqlite::types::Value::Text(date_for_days_ago(0)));
        }
        "Yesterday" => {
            clauses.push("date_str = ?".to_string());
            values.push(rusqlite::types::Value::Text(date_for_days_ago(1)));
        }
        "Last 7 Days" => {
            clauses.push("ts >= ?".to_string());
            values.push(rusqlite::types::Value::Integer(unix_now() - 7 * 86_400));
        }
        "Last 30 Days" => {
            clauses.push("ts >= ?".to_string());
            values.push(rusqlite::types::Value::Integer(unix_now() - 30 * 86_400));
        }
        exact => {
            clauses.push("date_str = ?".to_string());
            values.push(rusqlite::types::Value::Text(exact.to_string()));
        }
    }

    match q.time_filter.as_str() {
        "" | "All Day" => {}
        "Last 1h" => {
            clauses.push("ts >= ?".to_string());
            values.push(rusqlite::types::Value::Integer(unix_now() - 3600));
        }
        "Last 6h" => {
            clauses.push("ts >= ?".to_string());
            values.push(rusqlite::types::Value::Integer(unix_now() - 6 * 3600));
        }
        "Morning (06-12)" => clauses.push("hour >= 6 AND hour < 12".to_string()),
        "Afternoon (12-18)" => clauses.push("hour >= 12 AND hour < 18".to_string()),
        "Evening (18-24)" => clauses.push("hour >= 18 AND hour < 24".to_string()),
        "Night (00-06)" => clauses.push("hour >= 0 AND hour < 6".to_string()),
        _ => {}
    }

    if !q.action_filter.is_empty() && q.action_filter != "All" {
        clauses.push("action = ?".to_string());
        values.push(rusqlite::types::Value::Text(q.action_filter.clone()));
    }

    let search = q.search.trim().to_ascii_lowercase();
    if !search.is_empty() {
        let pat = format!("%{search}%");
        clauses.push("(LOWER(rel_path) LIKE ? OR LOWER(summary) LIKE ?)".to_string());
        values.push(rusqlite::types::Value::Text(pat.clone()));
        values.push(rusqlite::types::Value::Text(pat));
    }

    let where_sql = if clauses.is_empty() {
        String::new()
    } else {
        format!("WHERE {}", clauses.join(" AND "))
    };
    let order_sql = if q.asc {
        "ORDER BY ts ASC, id ASC"
    } else {
        "ORDER BY ts DESC, id DESC"
    };
    let lim = q.limit.clamp(1, 2000) as i64;
    let sql = format!(
        "SELECT id, ts, date_str, time_str, project_root, rel_path, action, source, user_name, size_bytes, summary, (diff_text IS NOT NULL AND LENGTH(diff_text) > 0)
         FROM edit_logs {where_sql} {order_sql} LIMIT {lim}"
    );

    let mut stmt = conn
        .prepare(&sql)
        .map_err(|e| format!("SQLite query prepare error: {e}"))?;
    let rows_iter = stmt
        .query_map(rusqlite::params_from_iter(values.iter()), |r| {
            Ok(EditLogRow {
                id: r.get(0)?,
                ts: r.get(1)?,
                date_str: r.get(2)?,
                time_str: r.get(3)?,
                project_root: r.get(4)?,
                rel_path: r.get(5)?,
                action: r.get(6)?,
                source: r.get(7)?,
                user_name: r.get(8)?,
                size_bytes: r.get::<_, i64>(9)?.max(0) as u64,
                summary: r.get(10)?,
                has_diff: r.get::<_, i64>(11)? != 0,
            })
        })
        .map_err(|e| format!("SQLite query error: {e}"))?;

    let mut out = Vec::new();
    for r in rows_iter {
        if let Ok(item) = r {
            out.push(item);
        }
    }

    let mut days = Vec::new();
    if let Ok(mut dstmt) = conn.prepare("SELECT DISTINCT date_str FROM edit_logs ORDER BY date_str DESC LIMIT 60") {
        if let Ok(diter) = dstmt.query_map([], |r| r.get::<_, String>(0)) {
            for d in diter.flatten() {
                days.push(d);
            }
        }
    }

    Ok((out, days))
}

pub fn query_logs(q: &EditLogQuery) -> Result<(Vec<EditLogRow>, Vec<String>), String> {
    let conn = open_db()?;
    query_conn(&conn, q)
}

pub fn read_log_diff(id: i64) -> Result<Option<String>, String> {
    let conn = open_db()?;
    let res: Result<Option<String>, _> =
        conn.query_row("SELECT diff_text FROM edit_logs WHERE id = ?1", params![id], |r| r.get(0));
    match res {
        Ok(d) => Ok(d),
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
        Err(e) => Err(format!("SQLite diff read error: {e}")),
    }
}

pub fn clear_logs(project_root: Option<&str>) -> Result<usize, String> {
    let conn = open_db()?;
    let count = if let Some(proj) = project_root {
        let p = normalize_project_root(proj);
        conn.execute(
            "DELETE FROM edit_logs WHERE LOWER(project_root) = LOWER(?1)",
            params![p],
        )
        .map_err(|e| format!("SQLite clear error: {e}"))?
    } else {
        conn.execute("DELETE FROM edit_logs", [])
            .map_err(|e| format!("SQLite clear error: {e}"))?
    };
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sqlite_insert_filter_sort_and_diff() {
        let conn = Connection::open_in_memory().unwrap();
        init_schema(&conn).unwrap();
        let now = unix_now();
        insert_job(
            &conn,
            now - 10,
            WriteJob {
                project_root: "D:/ProjA".into(),
                rel_path: "Source/A.cpp".into(),
                action: "inline_save".into(),
                source: "inline_editor".into(),
                user_name: "dev_user".into(),
                size_bytes: 120,
                summary: "first".into(),
                diff_text: Some("-old\n+new".into()),
            },
        )
        .unwrap();
        insert_job(
            &conn,
            now,
            WriteJob {
                project_root: "D:/ProjA".into(),
                rel_path: "Config/B.ini".into(),
                action: "p4_edit".into(),
                source: "p4".into(),
                user_name: "dev_user".into(),
                size_bytes: 40,
                summary: "second".into(),
                diff_text: None,
            },
        )
        .unwrap();

        let (desc_rows, days) = query_conn(
            &conn,
            &EditLogQuery {
                project_root: Some("D:/ProjA".into()),
                day_filter: "Today".into(),
                time_filter: "All Day".into(),
                action_filter: "All".into(),
                search: String::new(),
                asc: false,
                limit: 100,
            },
        )
        .unwrap();
        assert_eq!(desc_rows.len(), 2);
        assert_eq!(desc_rows[0].rel_path, "Config/B.ini");
        assert!(!days.is_empty());

        let (asc_rows, _) = query_conn(
            &conn,
            &EditLogQuery {
                project_root: Some("D:/ProjA".into()),
                day_filter: "All Days".into(),
                time_filter: "All Day".into(),
                action_filter: "inline_save".into(),
                search: "a.cpp".into(),
                asc: true,
                limit: 100,
            },
        )
        .unwrap();
        assert_eq!(asc_rows.len(), 1);
        assert!(asc_rows[0].has_diff);
    }

    #[test]
    fn normalize_and_dedup_same_root() {
        assert_eq!(normalize_project_root("d:\\ProjA\\"), "D:/ProjA");
        assert_eq!(normalize_project_root("D:/ProjA/"), "D:/ProjA");

        let conn = Connection::open_in_memory().unwrap();
        init_schema(&conn).unwrap();
        let now = unix_now();
        insert_job(
            &conn,
            now - 5,
            WriteJob {
                project_root: "d:\\ProjA\\".into(),
                rel_path: "Source/A.cpp".into(),
                action: "external_edit".into(),
                source: "p4_scan".into(),
                user_name: "dev".into(),
                size_bytes: 50,
                summary: "same".into(),
                diff_text: None,
            },
        )
        .unwrap();
        insert_job(
            &conn,
            now,
            WriteJob {
                project_root: "D:/ProjA/".into(),
                rel_path: "Source/A.cpp".into(),
                action: "external_edit".into(),
                source: "local_scan".into(),
                user_name: "dev".into(),
                size_bytes: 50,
                summary: "same".into(),
                diff_text: None,
            },
        )
        .unwrap();

        let (rows, _) = query_conn(
            &conn,
            &EditLogQuery {
                project_root: Some("d:/proja".into()),
                day_filter: "All Days".into(),
                time_filter: "All Day".into(),
                action_filter: "All".into(),
                search: String::new(),
                asc: false,
                limit: 100,
            },
        )
        .unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].project_root, "D:/ProjA");
    }
}

pub fn unified_to_diff_result(rel_path: String, unified: String) -> crate::compare::FileDiffResult {
    use crate::compare::{DiffLineKind, DiffRow, FileDiffResult};
    let mut full_rows = Vec::new();
    let mut added_lines = 0usize;
    let mut removed_lines = 0usize;
    let mut hunk_count = 0usize;
    let mut ln = 1usize;
    for line in unified.lines() {
        if line.starts_with("---") || line.starts_with("+++") {
            continue;
        }
        if line.starts_with("@@") {
            hunk_count += 1;
            full_rows.push(DiffRow {
                left_no: None,
                left_text: line.to_string(),
                left_kind: DiffLineKind::HunkHeader,
                left_segments: Vec::new(),
                right_no: None,
                right_text: line.to_string(),
                right_kind: DiffLineKind::HunkHeader,
                right_segments: Vec::new(),
            });
        } else if let Some(rest) = line.strip_prefix('+') {
            added_lines += 1;
            full_rows.push(DiffRow {
                left_no: None,
                left_text: String::new(),
                left_kind: DiffLineKind::Equal,
                left_segments: Vec::new(),
                right_no: Some(ln),
                right_text: rest.to_string(),
                right_kind: DiffLineKind::Insert,
                right_segments: Vec::new(),
            });
            ln += 1;
        } else if let Some(rest) = line.strip_prefix('-') {
            removed_lines += 1;
            full_rows.push(DiffRow {
                left_no: Some(ln),
                left_text: rest.to_string(),
                left_kind: DiffLineKind::Delete,
                left_segments: Vec::new(),
                right_no: None,
                right_text: String::new(),
                right_kind: DiffLineKind::Equal,
                right_segments: Vec::new(),
            });
        } else {
            let txt = line.strip_prefix(' ').unwrap_or(line).to_string();
            full_rows.push(DiffRow {
                left_no: Some(ln),
                left_text: txt.clone(),
                left_kind: DiffLineKind::Equal,
                left_segments: Vec::new(),
                right_no: Some(ln),
                right_text: txt,
                right_kind: DiffLineKind::Equal,
                right_segments: Vec::new(),
            });
            ln += 1;
        }
    }
    let hunk_rows = full_rows.clone();
    FileDiffResult {
        rel_path,
        is_binary: false,
        is_image: false,
        left_size: None,
        right_size: None,
        note: Some("Snapshot from SQLite local edit history".into()),
        full_rows,
        hunk_rows,
        hunk_count,
        unified,
        added_lines,
        removed_lines,
    }
}
