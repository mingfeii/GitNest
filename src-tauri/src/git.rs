use std::{
    path::{Path, PathBuf},
    process::{Command, Output},
    time::Instant,
};

#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(
    feature = "desktop",
    derive(serde::Serialize, serde::Deserialize),
    serde(rename_all = "camelCase")
)]
pub struct Change {
    pub path: String,
    pub original_path: Option<String>,
    pub index: char,
    pub worktree: char,
    pub conflict: bool,
    pub untracked: bool,
    pub submodule: bool,
}
impl Change {
    pub fn staged(&self) -> bool {
        !self.conflict && !self.untracked && self.index != '.'
    }
    pub fn unstaged(&self) -> bool {
        !self.conflict && (self.untracked || self.worktree != '.')
    }
}
#[derive(Clone, Debug, Default)]
#[cfg_attr(
    feature = "desktop",
    derive(serde::Serialize),
    serde(rename_all = "camelCase")
)]
pub struct Status {
    pub branch: Option<String>,
    pub oid: Option<String>,
    pub upstream: Option<String>,
    pub ahead: Option<u32>,
    pub behind: Option<u32>,
    pub changes: Vec<Change>,
    pub remotes: Vec<String>,
    pub upstream_remote: Option<String>,
    pub upstream_ref: Option<String>,
    pub index_snapshot: String,
}
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(
    feature = "desktop",
    derive(serde::Serialize, serde::Deserialize),
    serde(rename_all = "camelCase")
)]
pub struct PushTarget {
    pub branch: String,
    pub remote: String,
    pub destination: String,
    pub urls: Vec<String>,
    pub set_upstream: bool,
}
#[derive(Clone, Debug)]
#[cfg_attr(
    feature = "desktop",
    derive(serde::Serialize),
    serde(rename_all = "camelCase")
)]
pub struct Log {
    pub command: String,
    pub exit_code: Option<i32>,
    pub duration_ms: u64,
    pub output: String,
}

pub fn redact(input: &str) -> String {
    // Mask URI userinfo and query/fragment data; Git output is kept in memory only.
    let mut out = String::new();
    let mut rest = input;
    while let Some(i) = rest.find("://") {
        let (prefix, after) = rest.split_at(i + 3);
        out.push_str(prefix);
        let url_end = after
            .find(|c: char| c.is_whitespace() || c == '\'' || c == '"')
            .unwrap_or(after.len());
        let url = &after[..url_end];
        let authority_end = url.find(['/', '\\', '?', '#']).unwrap_or(url.len());
        let authority = &url[..authority_end];
        if let Some(at) = authority.rfind('@') {
            out.push_str("[redacted]@");
            out.push_str(&authority[at + 1..]);
        } else {
            out.push_str(authority);
        }
        let path = &url[authority_end..];
        if let Some(query) = path.find(['?', '#']) {
            out.push_str(&path[..query]);
            out.push_str("[redacted query/fragment]");
        } else {
            out.push_str(path);
        }
        rest = &after[url_end..];
    }
    out.push_str(rest);
    out
}
fn utf8(bytes: &[u8]) -> Result<&str, String> {
    std::str::from_utf8(bytes).map_err(|_| {
        "Git returned non-UTF-8 text/path; use the terminal for this repository.".into()
    })
}
fn xy(s: &str) -> Result<(char, char), String> {
    let mut it = s.chars();
    match (it.next(), it.next(), it.next()) {
        (Some(x), Some(y), None) => Ok((x, y)),
        _ => Err("Invalid porcelain XY".into()),
    }
}
pub fn parse_status(data: &[u8]) -> Result<Status, String> {
    let mut status = Status::default();
    let mut records = data.split(|&b| b == 0);
    while let Some(raw) = records.next() {
        if raw.is_empty() {
            continue;
        }
        let r = utf8(raw)?;
        if let Some(s) = r.strip_prefix("# branch.oid ") {
            if s != "(initial)" {
                status.oid = Some(s.into());
            }
        } else if let Some(s) = r.strip_prefix("# branch.head ") {
            if s != "(detached)" {
                status.branch = Some(s.into());
            }
        } else if let Some(s) = r.strip_prefix("# branch.upstream ") {
            status.upstream = Some(s.into());
        } else if let Some(s) = r.strip_prefix("# branch.ab ") {
            let mut parts = s.split_whitespace();
            status.ahead = parts
                .next()
                .and_then(|p| p.strip_prefix('+'))
                .and_then(|p| p.parse().ok());
            status.behind = parts
                .next()
                .and_then(|p| p.strip_prefix('-'))
                .and_then(|p| p.parse().ok());
        } else if r.starts_with("# ") {
            continue;
        } else if let Some(path) = r.strip_prefix("? ") {
            status.changes.push(Change {
                path: path.into(),
                original_path: None,
                index: '.',
                worktree: '?',
                conflict: false,
                untracked: true,
                submodule: false,
            });
        } else {
            let kind = raw[0];
            let count = match kind {
                b'1' => 9,
                b'2' => 10,
                b'u' => 11,
                _ => return Err(format!("Unsupported porcelain record: {}", kind as char)),
            };
            let f: Vec<_> = r.splitn(count, ' ').collect();
            if f.len() != count {
                return Err("Malformed Git porcelain status".into());
            }
            let (index, worktree) = xy(f[1])?;
            let original_path = if kind == b'2' {
                Some(utf8(records.next().ok_or("Missing rename source")?)?.to_string())
            } else {
                None
            };
            status.changes.push(Change {
                path: f[count - 1].into(),
                original_path,
                index,
                worktree,
                conflict: kind == b'u',
                untracked: false,
                submodule: f[2].starts_with('S'),
            });
        }
    }
    Ok(status)
}

pub struct Git {
    pub logs: Vec<Log>,
}
impl Git {
    pub fn new() -> Self {
        Self { logs: vec![] }
    }
    fn command(root: &Path, args: &[&str]) -> Command {
        let mut command = Command::new("git");
        command
            .current_dir(root)
            .args(["--no-pager", "--literal-pathspecs", "-c", "color.ui=false"])
            .args(args)
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GCM_INTERACTIVE", "Never")
            .env("GIT_NO_REPLACE_OBJECTS", "1");
        for name in [
            "GIT_DIR",
            "GIT_WORK_TREE",
            "GIT_INDEX_FILE",
            "GIT_COMMON_DIR",
            "GIT_OBJECT_DIRECTORY",
            "GIT_ALTERNATE_OBJECT_DIRECTORIES",
            "GIT_NAMESPACE",
            "GIT_PREFIX",
            "GIT_CONFIG_COUNT",
            "GIT_CONFIG_PARAMETERS",
            "GIT_TRACE",
            "GIT_TRACE_CURL",
            "GIT_TRACE_PACKET",
            "GIT_CURL_VERBOSE",
        ] {
            command.env_remove(name);
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x08000000);
        }
        command
    }
    fn raw(&mut self, root: &Path, args: &[&str], visible: bool) -> Result<Output, String> {
        let start = Instant::now();
        let result = Self::command(root, args).output();
        let duration_ms = start.elapsed().as_millis() as u64;
        let label = if args.first() == Some(&"commit") {
            "git commit [message omitted]".into()
        } else {
            redact(&format!(
                "git {}",
                args.iter()
                    .map(|s| format!("{s:?}"))
                    .collect::<Vec<_>>()
                    .join(" ")
            ))
        };
        match result {
            Ok(output) => {
                if visible || !output.status.success() {
                    let combined = format!(
                        "{}{}",
                        String::from_utf8_lossy(&output.stdout),
                        String::from_utf8_lossy(&output.stderr)
                    );
                    let safe = redact(&combined);
                    let truncated: String = safe.chars().take(12000).collect();
                    self.logs.push(Log {
                        command: label,
                        exit_code: output.status.code(),
                        duration_ms,
                        output: if truncated.len() < safe.len() {
                            format!("{truncated}\n[output truncated]")
                        } else {
                            truncated
                        },
                    });
                }
                Ok(output)
            }
            Err(e) => {
                let msg = format!("Unable to start Git: {e}");
                self.logs.push(Log {
                    command: label,
                    exit_code: None,
                    duration_ms,
                    output: msg.clone(),
                });
                Err(msg)
            }
        }
    }
    pub fn checked(
        &mut self,
        root: &Path,
        args: &[&str],
        visible: bool,
    ) -> Result<Vec<u8>, String> {
        let output = self.raw(root, args, visible)?;
        if !output.status.success() {
            let msg = redact(&String::from_utf8_lossy(&output.stderr));
            return Err(format!(
                "Git exited {}: {}",
                output
                    .status
                    .code()
                    .map_or("unknown".to_string(), |c| c.to_string()),
                msg.chars().take(4000).collect::<String>()
            ));
        }
        Ok(output.stdout)
    }
    pub fn root(&mut self, path: &Path) -> Result<PathBuf, String> {
        let dir = path
            .canonicalize()
            .map_err(|e| format!("Cannot access directory: {e}"))?;
        if !dir.is_dir() {
            return Err("Select a repository directory.".into());
        }
        let bytes = self.checked(&dir, &["rev-parse", "--show-toplevel"], false)?;
        let root = Path::new(utf8(&bytes)?.trim_end_matches(['\r', '\n']))
            .canonicalize()
            .map_err(|e| e.to_string())?;
        Ok(root)
    }
    pub fn validate(&mut self, root: &Path) -> Result<(), String> {
        if self.root(root)? != root {
            return Err("Registered repository root changed; re-add it.".into());
        }
        Ok(())
    }
    fn config(&mut self, root: &Path, key: &str) -> Result<Option<String>, String> {
        // git config --get returns 1 when unset.
        let log_len = self.logs.len();
        let output = self.raw(root, &["config", "--get", key], false)?;
        if output.status.code() == Some(1) {
            self.logs.truncate(log_len);
            return Ok(None);
        }
        if !output.status.success() {
            return Err("Unable to read Git configuration.".into());
        }
        Ok(Some(
            utf8(&output.stdout)?.trim_end_matches(['\r', '\n']).into(),
        ))
    }
    pub fn status(&mut self, root: &Path) -> Result<Status, String> {
        self.validate(root)?;
        let data = self.checked(
            root,
            &[
                "status",
                "--porcelain=v2",
                "--branch",
                "-z",
                "--untracked-files=all",
                "--ignore-submodules=none",
            ],
            false,
        )?;
        let mut s = parse_status(&data)?;
        let remotes = self.checked(root, &["remote"], false)?;
        s.remotes = utf8(&remotes)?.lines().map(str::to_string).collect();
        if let Some(b) = &s.branch {
            s.upstream_remote = self.config(root, &format!("branch.{b}.remote"))?;
            s.upstream_ref = self.config(root, &format!("branch.{b}.merge"))?;
        }
        let index = self.checked(root, &["ls-files", "--stage", "-z"], false)?;
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        index.hash(&mut hasher);
        s.index_snapshot = format!("{:016x}", hasher.finish());
        Ok(s)
    }
    fn ensure_normal(&mut self, root: &Path) -> Result<(), String> {
        let markers = [
            "MERGE_HEAD",
            "CHERRY_PICK_HEAD",
            "REVERT_HEAD",
            "rebase-merge",
            "rebase-apply",
            "sequencer",
        ];
        let mut args = vec!["rev-parse"];
        for marker in markers {
            args.extend(["--git-path", marker]);
        }
        let bytes = self.checked(root, &args, false)?;
        let paths: Vec<_> = utf8(&bytes)?.lines().collect();
        if paths.len() != markers.len() {
            return Err("Cannot safely determine Git operation state.".into());
        }
        for path in paths {
            if root.join(Path::new(path)).exists() {
                return Err(
                    "Another Git operation is in progress. Finish it in a terminal first.".into(),
                );
            }
        }
        Ok(())
    }
    pub fn stage(&mut self, root: &Path, paths: &[String], unstage: bool) -> Result<(), String> {
        let s = self.status(root)?;
        if paths.is_empty() {
            return Err("Select at least one file.".into());
        }
        let mut selected: Vec<String> = vec![];
        for path in paths {
            let c = s
                .changes
                .iter()
                .find(|c| &c.path == path)
                .ok_or("File status changed; refresh first.")?;
            if c.conflict {
                return Err("Resolve conflicts in a terminal first.".into());
            }
            if (unstage && !c.staged()) || (!unstage && !c.unstaged()) {
                return Err("File status changed; refresh first.".into());
            }
            if !selected.contains(path) {
                selected.push(path.clone());
            }
            // A staged rename has two index paths; unstaging must restore both.
            if unstage {
                if let Some(old) = &c.original_path {
                    if !selected.contains(old) {
                        selected.push(old.clone());
                    }
                }
            } else if c.worktree == 'R' || c.worktree == 'C' {
                if let Some(old) = &c.original_path {
                    if !selected.contains(old) {
                        selected.push(old.clone());
                    }
                }
            }
        }
        let mut args = if !unstage {
            vec!["add", "--"]
        } else if s.oid.is_some() {
            vec!["restore", "--staged", "--"]
        } else {
            vec!["update-index", "--force-remove", "--"]
        };
        args.extend(selected.iter().map(String::as_str));
        self.checked(root, &args, true)?;
        Ok(())
    }
    pub fn commit(
        &mut self,
        root: &Path,
        message: &str,
        branch: &str,
        oid: Option<&str>,
        index_snapshot: &str,
    ) -> Result<(), String> {
        if message.trim().is_empty() {
            return Err("Commit message cannot be empty.".into());
        }
        let s = self.status(root)?;
        self.ensure_normal(root)?;
        if s.branch.as_deref() != Some(branch)
            || s.oid.as_deref() != oid
            || s.index_snapshot != index_snapshot
        {
            return Err("HEAD or staged contents changed. Refresh and confirm again.".into());
        }
        if s.changes.iter().any(|c| c.conflict) || !s.changes.iter().any(Change::staged) {
            return Err("Commit requires staged changes and no conflicts.".into());
        }
        self.checked(root, &["commit", "-m", message], true)?;
        Ok(())
    }
    fn remote(s: &Status, remote: &str) -> Result<(), String> {
        if remote.starts_with('-') || !s.remotes.iter().any(|r| r == remote) {
            return Err("Select a configured remote.".into());
        }
        Ok(())
    }
    pub fn fetch(&mut self, root: &Path, remote: &str) -> Result<(), String> {
        let s = self.status(root)?;
        Self::remote(&s, remote)?;
        self.checked(
            root,
            &["fetch", "--no-recurse-submodules", "--", remote],
            true,
        )?;
        Ok(())
    }
    pub fn pull(
        &mut self,
        root: &Path,
        branch: &str,
        remote: &str,
        destination: &str,
        oid: &str,
    ) -> Result<(), String> {
        let s = self.status(root)?;
        self.ensure_normal(root)?;
        if s.branch.as_deref() != Some(branch)
            || s.oid.as_deref() != Some(oid)
            || s.upstream_remote.as_deref() != Some(remote)
            || s.upstream_ref.as_deref() != Some(destination)
        {
            return Err("HEAD/upstream changed; refresh first.".into());
        }
        Self::remote(&s, remote)?;
        if !destination.starts_with("refs/heads/") {
            return Err("Upstream must be a remote branch.".into());
        }
        if !s.changes.is_empty() {
            return Err("Pull requires a clean working tree in M1.".into());
        }
        self.checked(
            root,
            &[
                "pull",
                "--ff-only",
                "--no-rebase",
                "--no-recurse-submodules",
                "--",
                remote,
                destination,
            ],
            true,
        )?;
        Ok(())
    }
    pub fn push_target(&mut self, root: &Path, remote: &str) -> Result<PushTarget, String> {
        let s = self.status(root)?;
        let branch = s
            .branch
            .clone()
            .ok_or("Detached HEAD: create a branch first.")?;
        if s.oid.is_none() {
            return Err("Create a commit before pushing.".into());
        }
        Self::remote(&s, remote)?;
        let (destination, set_upstream) =
            match (&s.upstream_remote, &s.upstream_ref) {
                (Some(r), Some(reference)) if r == remote => (reference.clone(), false),
                (None, None) => (format!("refs/heads/{branch}"), true),
                _ => return Err(
                    "Selected remote differs from configured upstream, or upstream is incomplete."
                        .into(),
                ),
            };
        if !destination.starts_with("refs/heads/") {
            return Err("Upstream is not a branch.".into());
        }
        let bytes = self.checked(
            root,
            &["remote", "get-url", "--push", "--all", remote],
            false,
        )?;
        let urls: Vec<_> = utf8(&bytes)?.lines().map(redact).collect();
        if urls.len() != 1 {
            return Err("Multiple push URLs are unsupported in M1; use terminal.".into());
        }
        Ok(PushTarget {
            branch,
            remote: remote.into(),
            destination,
            urls,
            set_upstream,
        })
    }
    pub fn push(&mut self, root: &Path, target: &PushTarget, oid: &str) -> Result<(), String> {
        let actual = self.push_target(root, &target.remote)?;
        let s = self.status(root)?;
        if actual != *target
            || s.oid.as_deref() != Some(oid)
            || s.branch.as_deref() != Some(&target.branch)
        {
            return Err("Push target or HEAD changed. Confirm again.".into());
        }
        let refspec = format!("HEAD:{}", target.destination);
        let mut args = vec![
            "-c",
            "push.followTags=false",
            "-c",
            "push.recurseSubmodules=no",
            "push",
            "--no-follow-tags",
            "--no-recurse-submodules",
        ];
        if target.set_upstream {
            args.push("--set-upstream");
        }
        args.extend(["--", target.remote.as_str(), refspec.as_str()]);
        self.checked(root, &args, true)?;
        Ok(())
    }
}

#[path = "versions.rs"]
mod versions;
pub use versions::SwitchRequest;
#[cfg(feature = "desktop")]
pub use versions::{BranchListing, CommitInfo, CommitPage};

#[path = "submodules.rs"]
mod submodules;
pub use submodules::SubmoduleRequest;
#[cfg(feature = "desktop")]
pub use submodules::{RemoteUpgradePlan, SubmodulePlan, SubmoduleReport, SubmoduleTree};

#[path = "diff.rs"]
mod diff;
pub use diff::DiffRequest;
#[cfg(feature = "desktop")]
pub use diff::{DiffFile, DiffListing, DiffPreview};

#[path = "manifest.rs"]
mod manifest;
#[cfg(feature = "desktop")]
pub use manifest::VersionManifest;

#[path = "detached.rs"]
mod detached;
#[cfg(feature = "desktop")]
pub use detached::{DetachedPlan, DetachedResult, DetachedTarget};
