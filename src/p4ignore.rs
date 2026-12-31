use std::path::Path;

#[derive(Debug, Clone)]
struct Rule {
    negated: bool,
    anchored: bool,
    dir_only: bool,
    pattern: String,
    scope_prefix: Option<String>,
    raw_rule: String,
    source_file: String,
    line_no: usize,
}

#[derive(Debug, Clone, Default)]
pub struct IgnoreExplanation {
    pub ignored: bool,
    pub matched_rule: Option<String>,
    pub scope: String,
    pub source_file: String,
    pub line_no: usize,
}

#[derive(Debug, Clone, Default)]
pub struct IgnoreRules {
    rules: Vec<Rule>,
}

impl IgnoreRules {
    pub fn extend(&mut self, other: IgnoreRules) {
        self.rules.extend(other.rules);
    }

    /// Load `.p4ignore.txt` and `.p4ignore` from `root` if present.
    pub fn load_from_root(root: &Path) -> Self {
        let mut out = Self::default();
        for name in [".p4ignore.txt", ".p4ignore", ".gitignore"] {
            let p = root.join(name);
            if let Ok(text) = std::fs::read_to_string(p) {
                out.parse_str_with_source(&text, "", name);
            }
        }
        out
    }

    /// Load `.p4ignore.txt` and `.p4ignore` from `root` and its direct child directories.
    pub fn load_from_root_with_children(root: &Path) -> Self {
        let mut out = Self::load_from_root(root);
        if let Ok(rd) = std::fs::read_dir(root) {
            for entry in rd.flatten() {
                let p = entry.path();
                if !p.is_dir() {
                    continue;
                }
                let name = entry.file_name().to_string_lossy().to_string();
                if name.eq_ignore_ascii_case(".git") {
                    continue;
                }
                for ign in [".p4ignore.txt", ".p4ignore"] {
                    let ip = p.join(ign);
                    if let Ok(text) = std::fs::read_to_string(ip) {
                        out.parse_str_with_source(&text, &name, &format!("{name}/{ign}"));
                    }
                }
            }
        }
        out
    }

    pub fn parse_str(&mut self, text: &str) {
        self.parse_str_with_prefix(text, "");
    }

    pub fn parse_str_with_prefix(&mut self, text: &str, prefix: &str) {
        self.parse_str_with_source(text, prefix, ".p4ignore.txt");
    }

    pub fn parse_str_with_source(&mut self, text: &str, prefix: &str, source_file: &str) {
        let norm_prefix = prefix.replace('\\', "/").trim_matches('/').to_ascii_lowercase();
        let scope_prefix = if norm_prefix.is_empty() {
            None
        } else {
            Some(norm_prefix)
        };
        for (line_idx, raw_line) in text.lines().enumerate() {
            let mut line = raw_line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let negated = if let Some(rest) = line.strip_prefix('!') {
                line = rest.trim();
                true
            } else {
                false
            };
            let anchored = if let Some(rest) = line.strip_prefix('/') {
                line = rest;
                true
            } else {
                false
            };
            let dir_only = if let Some(rest) = line.strip_suffix('/') {
                line = rest;
                true
            } else {
                false
            };
            let mut norm = line.replace('\\', "/").to_ascii_lowercase();
            while let Some(rest) = norm.strip_prefix("**/") {
                norm = rest.to_string();
            }
            if norm.is_empty() {
                continue;
            }
            self.rules.push(Rule {
                negated,
                anchored,
                dir_only,
                pattern: norm,
                scope_prefix: scope_prefix.clone(),
                raw_rule: raw_line.trim().to_string(),
                source_file: source_file.to_string(),
                line_no: line_idx + 1,
            });
        }
    }

    pub fn is_ignored(&self, rel_path: &str, is_dir: bool) -> bool {
        self.explain_path(rel_path, is_dir).ignored
    }

    pub fn explain_path(&self, rel_path: &str, is_dir: bool) -> IgnoreExplanation {
        if self.rules.is_empty() {
            return IgnoreExplanation::default();
        }
        let norm = rel_path
            .replace('\\', "/")
            .trim_start_matches('/')
            .to_ascii_lowercase();

        let mut ignored = false;
        let mut matched_rule: Option<String> = None;
        let mut scope = String::from("root");
        let mut source_file = String::new();
        let mut line_no = 0usize;
        for rule in &self.rules {
            let target = if let Some(ref sp) = rule.scope_prefix {
                if norm == *sp {
                    continue;
                }
                if norm.len() > sp.len()
                    && norm.starts_with(sp.as_str())
                    && norm.as_bytes()[sp.len()] == b'/'
                {
                    &norm[sp.len() + 1..]
                } else {
                    continue;
                }
            } else {
                norm.as_str()
            };
            let file_name = target.rsplit('/').next().unwrap_or(target);
            if rule.dir_only && !is_dir {
                if !target.split('/').any(|seg| wildcard_match(&rule.pattern, seg)) {
                    continue;
                }
                ignored = !rule.negated;
                matched_rule = Some(rule.raw_rule.clone());
                scope = rule.scope_prefix.clone().unwrap_or_else(|| "root".into());
                source_file = rule.source_file.clone();
                line_no = rule.line_no;
                continue;
            }
            let matched = if rule.anchored || rule.pattern.contains('/') {
                wildcard_match(&rule.pattern, target)
                    && (rule.pattern.contains('/') || !target.contains('/'))
                    || (rule.pattern.ends_with("/*")
                        && target.starts_with(&rule.pattern[..rule.pattern.len() - 1]))
            } else {
                wildcard_match(&rule.pattern, file_name)
                    || target.split('/').any(|seg| wildcard_match(&rule.pattern, seg))
            };
            if matched {
                ignored = !rule.negated;
                matched_rule = Some(rule.raw_rule.clone());
                scope = rule.scope_prefix.clone().unwrap_or_else(|| "root".into());
                source_file = rule.source_file.clone();
                line_no = rule.line_no;
            }
        }
        IgnoreExplanation {
            ignored,
            matched_rule,
            scope,
            source_file,
            line_no,
        }
    }
}

/// Simple glob wildcard matcher supporting `*` (matches any sequence of chars).
fn wildcard_match(pattern: &str, text: &str) -> bool {
    let p = pattern.as_bytes();
    let t = text.as_bytes();
    let (mut pi, mut ti) = (0usize, 0usize);
    let mut star_pi: Option<usize> = None;
    let mut star_ti = 0usize;

    while ti < t.len() {
        if pi < p.len() && (p[pi] == b'?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == b'*' {
            star_pi = Some(pi);
            star_ti = ti;
            pi += 1;
        } else if let Some(sp) = star_pi {
            pi = sp + 1;
            star_ti += 1;
            ti = star_ti;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == b'*' {
        pi += 1;
    }
    pi == p.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn honors_p4ignore_comments_wildcards_and_negation() {
        let mut r = IgnoreRules::default();
        r.parse_str(
            "\
# comment
/*.sln
*.suo
*.tmp
*/Intermediate/*
*/Saved/*
.idea/
!.idea/runConfigurations
",
        );
        assert!(r.is_ignored("UE5.sln", false));
        assert!(!r.is_ignored("Sub/Project.sln", false));
        assert!(r.is_ignored("MyGame/Intermediate/Build.tmp", false));
        assert!(r.is_ignored("MyGame/Saved/Logs/app.log", false));
        assert!(r.is_ignored("foo/bar.suo", false));
        assert!(r.is_ignored(".idea", true));
        assert!(!r.is_ignored("MyGame/Source/Player.cpp", false));
    }

    #[test]
    fn honors_nested_scope_and_editor_globs() {
        let mut r = IgnoreRules::default();
        r.parse_str(
            "\
/Engine/Binaries/Win64/UnrealEditor*
/Engine/Plugins/**/Binaries/Win64/UnrealEditor*
",
        );
        r.parse_str_with_prefix(
            "\
*.pdb
!Plugins/Shared/Keep.pdb
",
            "MyGame",
        );
        assert!(r.is_ignored("Engine/Binaries/Win64/UnrealEditor.pdb", false));
        assert!(r.is_ignored("Engine/Plugins/Runtime/Foo/Binaries/Win64/UnrealEditor-Foo.dll", false));
        assert!(!r.is_ignored("Engine/Binaries/Win64/zen.exe", false));
        assert!(r.is_ignored("MyGame/Binaries/Win64/Game.pdb", false));
        assert!(!r.is_ignored("MyGame/Plugins/Shared/Keep.pdb", false));
        assert!(!r.is_ignored("Other/Game.pdb", false));
    }

    #[test]
    fn explains_matching_and_negated_rules() {
        let mut r = IgnoreRules::default();
        r.parse_str_with_prefix("*.pdb\n!Plugins/Shared/Keep.pdb\n", "MyGame");
        let ex1 = r.explain_path("MyGame/Binaries/Win64/Game.pdb", false);
        assert!(ex1.ignored);
        assert_eq!(ex1.matched_rule.as_deref(), Some("*.pdb"));
        assert_eq!(ex1.scope, "mygame");

        let ex2 = r.explain_path("MyGame/Plugins/Shared/Keep.pdb", false);
        assert!(!ex2.ignored);
        assert_eq!(ex2.matched_rule.as_deref(), Some("!Plugins/Shared/Keep.pdb"));
    }
}
