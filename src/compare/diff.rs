use super::*;

pub(super) fn read_text_lossy(path: &Path) -> Result<String, String> {
    let bytes = fs::read(path).map_err(|e| e.to_string())?;
    let sample = &bytes[..bytes.len().min(4096)];
    if sample.contains(&0) {
        return Err("Binary content detected (NUL byte).".into());
    }
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

pub(super) fn inline_segments(old: &str, new: &str) -> (Vec<DiffSegment>, Vec<DiffSegment>) {
    let d = TextDiff::from_words(old, new);
    let mut left_segs = Vec::new();
    let mut right_segs = Vec::new();
    for change in d.iter_all_changes() {
        let s = change.value().to_string();
        match change.tag() {
            ChangeTag::Equal => {
                left_segs.push(DiffSegment {
                    text: s.clone(),
                    emphasized: false,
                });
                right_segs.push(DiffSegment {
                    text: s,
                    emphasized: false,
                });
            }
            ChangeTag::Delete => left_segs.push(DiffSegment {
                text: s,
                emphasized: true,
            }),
            ChangeTag::Insert => right_segs.push(DiffSegment {
                text: s,
                emphasized: true,
            }),
        }
    }
    (left_segs, right_segs)
}

/// Pair consecutive Delete + Insert lines into aligned side-by-side rows with inline word highlights.
pub(super) fn build_paired_rows(changes: &[(ChangeTag, usize, String)]) -> Vec<DiffRow> {
    let mut rows = Vec::new();
    let mut i = 0usize;
    while i < changes.len() {
        let (tag, line_no, ref text) = changes[i];
        match tag {
            ChangeTag::Equal => {
                rows.push(DiffRow {
                    left_no: Some(line_no),
                    right_no: Some(line_no),
                    left_text: text.clone(),
                    right_text: text.clone(),
                    left_kind: DiffLineKind::Equal,
                    right_kind: DiffLineKind::Equal,
                    left_segments: vec![],
                    right_segments: vec![],
                });
                i += 1;
            }
            ChangeTag::Delete => {
                let del_start = i;
                while i < changes.len() && changes[i].0 == ChangeTag::Delete {
                    i += 1;
                }
                let del_slice = &changes[del_start..i];

                let ins_start = i;
                while i < changes.len() && changes[i].0 == ChangeTag::Insert {
                    i += 1;
                }
                let ins_slice = &changes[ins_start..i];

                let pair_len = del_slice.len().max(ins_slice.len());
                for k in 0..pair_len {
                    match (del_slice.get(k), ins_slice.get(k)) {
                        (Some((_, lno, lt)), Some((_, rno, rt))) => {
                            let (lsegs, rsegs) = inline_segments(lt, rt);
                            rows.push(DiffRow {
                                left_no: Some(*lno),
                                right_no: Some(*rno),
                                left_text: lt.clone(),
                                right_text: rt.clone(),
                                left_kind: DiffLineKind::Delete,
                                right_kind: DiffLineKind::Insert,
                                left_segments: lsegs,
                                right_segments: rsegs,
                            });
                        }
                        (Some((_, lno, lt)), None) => {
                            rows.push(DiffRow {
                                left_no: Some(*lno),
                                right_no: None,
                                left_text: lt.clone(),
                                right_text: String::new(),
                                left_kind: DiffLineKind::Delete,
                                right_kind: DiffLineKind::Equal,
                                left_segments: vec![],
                                right_segments: vec![],
                            });
                        }
                        (None, Some((_, rno, rt))) => {
                            rows.push(DiffRow {
                                left_no: None,
                                right_no: Some(*rno),
                                left_text: String::new(),
                                right_text: rt.clone(),
                                left_kind: DiffLineKind::Equal,
                                right_kind: DiffLineKind::Insert,
                                left_segments: vec![],
                                right_segments: vec![],
                            });
                        }
                        (None, None) => {}
                    }
                }
            }
            ChangeTag::Insert => {
                rows.push(DiffRow {
                    left_no: None,
                    right_no: Some(line_no),
                    left_text: String::new(),
                    right_text: text.clone(),
                    left_kind: DiffLineKind::Equal,
                    right_kind: DiffLineKind::Insert,
                    left_segments: vec![],
                    right_segments: vec![],
                });
                i += 1;
            }
        }
    }
    rows
}

pub(super) fn build_hunk_rows(full_rows: &[DiffRow], context: usize) -> (Vec<DiffRow>, usize) {
    let changed_indices: Vec<usize> = full_rows
        .iter()
        .enumerate()
        .filter(|(_, r)| r.left_kind != DiffLineKind::Equal || r.right_kind != DiffLineKind::Equal)
        .map(|(i, _)| i)
        .collect();

    if changed_indices.is_empty() {
        return (Vec::new(), 0);
    }

    let mut ranges: Vec<(usize, usize)> = Vec::new();
    for idx in changed_indices {
        let start = idx.saturating_sub(context);
        let end = (idx + context + 1).min(full_rows.len());
        if let Some(last) = ranges.last_mut() {
            if start <= last.1 {
                last.1 = last.1.max(end);
                continue;
            }
        }
        ranges.push((start, end));
    }

    let hunk_count = ranges.len();
    let mut out = Vec::new();
    for (start, end) in ranges {
        let l_start = full_rows[start..end]
            .iter()
            .find_map(|r| r.left_no)
            .unwrap_or(0);
        let r_start = full_rows[start..end]
            .iter()
            .find_map(|r| r.right_no)
            .unwrap_or(0);
        let l_count = full_rows[start..end]
            .iter()
            .filter(|r| r.left_no.is_some())
            .count();
        let r_count = full_rows[start..end]
            .iter()
            .filter(|r| r.right_no.is_some())
            .count();
        let header = format!("@@ -{l_start},{l_count} +{r_start},{r_count} @@");
        out.push(DiffRow {
            left_no: None,
            right_no: None,
            left_text: header.clone(),
            right_text: header,
            left_kind: DiffLineKind::HunkHeader,
            right_kind: DiffLineKind::HunkHeader,
            left_segments: vec![],
            right_segments: vec![],
        });
        out.extend(full_rows[start..end].iter().cloned());
    }
    (out, hunk_count)
}

/// Build a rich diff result directly from two in-memory text strings (reused by both local Compare and P4 Depot Before/After).
pub fn diff_strings(
    rel_path: &str,
    left_text: &str,
    right_text: &str,
    context_lines: usize,
) -> FileDiffResult {
    let left_size = Some(left_text.len() as u64);
    let right_size = Some(right_text.len() as u64);

    let left_norm = left_text
        .trim_start_matches('\u{feff}')
        .replace("\r\n", "\n")
        .replace('\r', "\n");
    let right_norm = right_text
        .trim_start_matches('\u{feff}')
        .replace("\r\n", "\n")
        .replace('\r', "\n");
    let diff = TextDiff::from_lines(&left_norm, &right_norm);
    let unified = diff
        .unified_diff()
        .context_radius(context_lines)
        .header(&format!("BEFORE/{rel_path}"), &format!("AFTER/{rel_path}"))
        .to_string();

    let mut tagged_changes = Vec::new();
    let mut left_no = 1usize;
    let mut right_no = 1usize;
    let mut added_lines = 0usize;
    let mut removed_lines = 0usize;

    for change in diff.iter_all_changes() {
        let text = change
            .value()
            .trim_end_matches(&['\r', '\n'][..])
            .to_string();
        match change.tag() {
            ChangeTag::Equal => {
                tagged_changes.push((ChangeTag::Equal, left_no, text));
                left_no += 1;
                right_no += 1;
            }
            ChangeTag::Delete => {
                tagged_changes.push((ChangeTag::Delete, left_no, text));
                left_no += 1;
                removed_lines += 1;
            }
            ChangeTag::Insert => {
                tagged_changes.push((ChangeTag::Insert, right_no, text));
                right_no += 1;
                added_lines += 1;
            }
        }
    }

    let mut full_rows = build_paired_rows(&tagged_changes);
    let mut l_cur = 1usize;
    let mut r_cur = 1usize;
    for row in &mut full_rows {
        if row.left_kind == DiffLineKind::Equal && row.right_kind == DiffLineKind::Equal {
            row.left_no = Some(l_cur);
            row.right_no = Some(r_cur);
            l_cur += 1;
            r_cur += 1;
        } else {
            if row.left_no.is_some() {
                row.left_no = Some(l_cur);
                l_cur += 1;
            }
            if row.right_no.is_some() {
                row.right_no = Some(r_cur);
                r_cur += 1;
            }
        }
    }

    let (hunk_rows, hunk_count) = build_hunk_rows(&full_rows, context_lines);

    FileDiffResult {
        rel_path: rel_path.to_string(),
        full_rows,
        hunk_rows,
        unified,
        is_binary: false,
        is_image: false,
        note: None,
        left_size,
        right_size,
        added_lines,
        removed_lines,
        hunk_count,
    }
}

/// Produce rich diff preview matching gitclone's unified + hunk-collapsed paired side-by-side UX.
pub fn diff_files(left_root: &str, right_root: &str, rel_path: &str, context_lines: usize) -> FileDiffResult {
    let lpath = Path::new(left_root.trim()).join(rel_path);
    let rpath = Path::new(right_root.trim()).join(rel_path);
    let left_size = fs::metadata(&lpath).ok().map(|m| m.len());
    let right_size = fs::metadata(&rpath).ok().map(|m| m.len());

    if is_binary_ext(rel_path) {
        let ls = left_size.map(format_bytes).unwrap_or_else(|| "—".into());
        let rs = right_size.map(format_bytes).unwrap_or_else(|| "—".into());
        return FileDiffResult {
            rel_path: rel_path.to_string(),
            full_rows: vec![],
            hunk_rows: vec![],
            unified: String::new(),
            is_binary: true,
            is_image: is_image_ext(rel_path),
            note: Some(format!("Binary file — Project A: {ls}  |  Project B: {rs}")),
            left_size,
            right_size,
            added_lines: 0,
            removed_lines: 0,
            hunk_count: 0,
        };
    }

    let left_text = if lpath.exists() {
        match read_text_lossy(&lpath) {
            Ok(t) => t,
            Err(note) => {
                return FileDiffResult {
                    rel_path: rel_path.to_string(),
                    full_rows: vec![],
                    hunk_rows: vec![],
                    unified: String::new(),
                    is_binary: true,
                    is_image: false,
                    note: Some(note),
                    left_size,
                    right_size,
                    added_lines: 0,
                    removed_lines: 0,
                    hunk_count: 0,
                }
            }
        }
    } else {
        String::new()
    };

    let right_text = if rpath.exists() {
        match read_text_lossy(&rpath) {
            Ok(t) => t,
            Err(note) => {
                return FileDiffResult {
                    rel_path: rel_path.to_string(),
                    full_rows: vec![],
                    hunk_rows: vec![],
                    unified: String::new(),
                    is_binary: true,
                    is_image: false,
                    note: Some(note),
                    left_size,
                    right_size,
                    added_lines: 0,
                    removed_lines: 0,
                    hunk_count: 0,
                }
            }
        }
    } else {
        String::new()
    };

        let mut res = diff_strings(rel_path, &left_text, &right_text, context_lines);
    res.left_size = left_size;
    res.right_size = right_size;
    res

}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diff_strings_ignores_crlf_and_highlights_only_real_additions() {
        let left = "a\r\nb\r\nc\r\nd\r\ne\r\nf\r\ng\r\nh\r\ni\r\nj\r\n";
        let right = "a\nb\nc\nd\ne\nf\ng\nh\ni\nj\nadded1\nadded2\n";
        let res = diff_strings("test.cpp", left, right, 3);
        assert_eq!(res.added_lines, 2);
        assert_eq!(res.removed_lines, 0);
    }
    #[test]
    fn lockstep_compare_detects_mod_left_right_and_same() {
        let base = std::env::temp_dir().join(format!("versioning_test_{}", std::process::id()));
        let dir_a = base.join("proj_a");
        let dir_b = base.join("proj_b");
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(dir_a.join("Source")).unwrap();
        fs::create_dir_all(dir_b.join("Source")).unwrap();
        fs::create_dir_all(dir_a.join("Intermediate")).unwrap();

        fs::write(dir_a.join("Source/main.cpp"), "int a = 1;\nint b = 2;\n").unwrap();
        fs::write(dir_b.join("Source/main.cpp"), "int a = 1;\nint b = 99;\n").unwrap();
        fs::write(dir_a.join("Source/only_a.h"), "#pragma once\n").unwrap();
        fs::write(dir_b.join("Source/only_b.h"), "#pragma once\n").unwrap();
        fs::write(dir_a.join("Source/same.txt"), "hello world").unwrap();
        fs::write(dir_b.join("Source/same.txt"), "hello world").unwrap();
        // Ignored noise directory
        fs::write(dir_a.join("Intermediate/junk.tmp"), "ignore me").unwrap();

        let res = compare_projects(
            &dir_a.to_string_lossy(),
            &dir_b.to_string_lossy(),
            true,
            true,
            true,
        );
        assert!(res.error.is_none());
        assert_eq!(res.stats.modified, 1);
        assert_eq!(res.stats.only_left, 1);
        assert_eq!(res.stats.only_right, 1);
        assert_eq!(res.stats.identical, 1);

        let d = diff_files(
            &dir_a.to_string_lossy(),
            &dir_b.to_string_lossy(),
            "Source/main.cpp",
            3,
        );
        assert_eq!(d.added_lines, 1);
        assert_eq!(d.removed_lines, 1);
        assert_eq!(d.hunk_count, 1);
        assert!(!d.hunk_rows.is_empty());
        assert!(!d.unified.is_empty());

        let folders = summarize_changed_folders(&res.entries);
        assert_eq!(folders.len(), 1);
        assert_eq!(folders[0].folder, "Source");
        assert_eq!(folders[0].total_changed, 3);

        let _ = fs::remove_dir_all(&base);
    }
}
