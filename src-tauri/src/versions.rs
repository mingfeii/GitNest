use super::{utf8, Git};
use std::{
    collections::{HashMap, HashSet},
    path::Path,
};

#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(
    feature = "desktop",
    derive(serde::Serialize),
    serde(rename_all = "camelCase")
)]
pub struct Branch {
    pub reference: String,
    pub name: String,
    pub oid: String,
    pub remote: bool,
    pub current: bool,
    pub upstream: Option<String>,
    pub tracking: Option<String>,
    pub points_at_head: bool,
    pub contains_head: bool,
    pub reflog_source: bool,
    pub suggested_local: Option<String>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(
    feature = "desktop",
    derive(serde::Serialize),
    serde(rename_all = "camelCase")
)]
pub struct BranchListing {
    pub branches: Vec<Branch>,
    pub reflog_evidence: Option<String>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(
    feature = "desktop",
    derive(serde::Serialize),
    serde(rename_all = "camelCase")
)]
pub struct CommitInfo {
    pub oid: String,
    pub parents: Vec<String>,
    pub author: String,
    pub date: String,
    pub subject: String,
    pub decorations: String,
}
#[derive(Clone, Debug)]
#[cfg_attr(
    feature = "desktop",
    derive(serde::Serialize),
    serde(rename_all = "camelCase")
)]
pub struct CommitPage {
    pub commits: Vec<CommitInfo>,
    pub next_offset: Option<usize>,
}
#[derive(Clone, Debug)]
#[cfg_attr(
    feature = "desktop",
    derive(serde::Serialize, serde::Deserialize),
    serde(rename_all = "camelCase")
)]
pub struct SwitchRequest {
    pub mode: String,
    pub reference: Option<String>,
    pub oid: String,
    pub name: Option<String>,
    pub current_branch: Option<String>,
    pub current_oid: Option<String>,
}
const LOG_FORMAT: &str = "--format=%H%x00%P%x00%an%x00%aI%x00%s%x00%D";
fn valid_oid(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_hexdigit())
}
fn opt(s: &str) -> Option<String> {
    (!s.is_empty()).then(|| s.to_string())
}
fn parse_commits(data: &[u8]) -> Result<Vec<CommitInfo>, String> {
    if data.is_empty() {
        return Ok(vec![]);
    }
    let text = utf8(data)?;
    let fields: Vec<_> = text
        .strip_suffix('\0')
        .ok_or("Incomplete commit log output")?
        .split('\0')
        .collect();
    if fields.len() % 6 != 0 {
        return Err("Invalid commit log format".into());
    }
    fields
        .chunks_exact(6)
        .map(|f| {
            if !valid_oid(f[0]) || !f[1].split_whitespace().all(valid_oid) {
                return Err("Invalid commit object ID".into());
            }
            Ok(CommitInfo {
                oid: f[0].into(),
                parents: f[1].split_whitespace().map(str::to_string).collect(),
                author: f[2].into(),
                date: f[3].into(),
                subject: f[4].into(),
                decorations: f[5].into(),
            })
        })
        .collect()
}
impl Git {
    // Version reads do not scan the worktree or index. Mutation still uses full status.
    fn version_head(&mut self, root: &Path) -> Result<(Option<String>, Option<String>), String> {
        self.validate(root)?;
        let log_len = self.logs.len();
        let symbolic = self.raw(root, &["symbolic-ref", "--quiet", "HEAD"], false)?;
        let branch = if symbolic.status.success() {
            utf8(&symbolic.stdout)?
                .trim_end_matches(['\r', '\n'])
                .strip_prefix("refs/heads/")
                .map(str::to_string)
        } else if symbolic.status.code() == Some(1) {
            self.logs.truncate(log_len);
            None
        } else {
            return Err("Cannot read HEAD symbolic reference.".into());
        };
        let log_len = self.logs.len();
        let result = self.raw(
            root,
            &["rev-parse", "--verify", "--quiet", "HEAD^{commit}"],
            false,
        )?;
        let oid = if result.status.success() {
            let id = utf8(&result.stdout)?.trim();
            if !valid_oid(id) {
                return Err("Invalid HEAD object ID.".into());
            }
            Some(id.to_string())
        } else if result.status.code() == Some(1) && branch.is_some() {
            self.logs.truncate(log_len);
            None
        } else {
            return Err("Cannot resolve HEAD commit.".into());
        };
        Ok((branch, oid))
    }
    fn refs(&mut self, root: &Path) -> Result<Vec<Branch>, String> {
        let data=self.checked(root,&["for-each-ref","--sort=refname","--format=%(refname)%00%(objectname)%00%(upstream:short)%00%(upstream:track,nobracket)%00%(symref)","refs/heads/","refs/remotes/"],false)?;
        let mut refs = vec![];
        for line in utf8(&data)?.lines() {
            let f: Vec<_> = line.split('\0').collect();
            if f.len() != 5 || !valid_oid(f[1]) {
                return Err("Invalid branch output".into());
            }
            // origin/HEAD is a symbolic alias, not a switchable branch.
            if !f[4].is_empty() {
                continue;
            }
            let (name, remote) = if let Some(n) = f[0].strip_prefix("refs/heads/") {
                (n, false)
            } else if let Some(n) = f[0].strip_prefix("refs/remotes/") {
                (n, true)
            } else {
                continue;
            };
            refs.push(Branch {
                reference: f[0].into(),
                name: name.into(),
                oid: f[1].into(),
                remote,
                current: false,
                upstream: opt(f[2]),
                tracking: opt(f[3]),
                points_at_head: false,
                contains_head: false,
                reflog_source: false,
                suggested_local: None,
            });
        }
        Ok(refs)
    }
    pub fn versions(&mut self, root: &Path) -> Result<BranchListing, String> {
        let (branch, head_oid) = self.version_head(root)?;
        let remote_data = self.checked(root, &["remote"], false)?;
        let remotes: Vec<_> = utf8(&remote_data)?.lines().collect();
        let mut branches = self.refs(root)?;
        let mut contains = HashSet::new();
        let mut evidence = None;
        let mut source = None;
        if let Some(oid) = &head_oid {
            let data = self.checked(
                root,
                &[
                    "for-each-ref",
                    "--contains",
                    oid,
                    "--format=%(refname)",
                    "refs/heads/",
                    "refs/remotes/",
                ],
                false,
            )?;
            contains.extend(utf8(&data)?.lines().map(str::to_string));
            if branch.is_none() {
                // Only the newest checkout record can describe the last checkout.
                // Match its resulting OID and a known source branch; never infer uniqueness.
                let data = self.checked(
                    root,
                    &["reflog", "show", "-n", "100", "--format=%H%x00%gs", "HEAD"],
                    false,
                )?;
                for line in utf8(&data)?.lines() {
                    let Some((at, msg)) = line.split_once('\0') else {
                        continue;
                    };
                    let Some(move_text) = msg.strip_prefix("checkout: moving from ") else {
                        continue;
                    };
                    if at == oid {
                        if let Some((from, _)) = move_text.split_once(" to ") {
                            if branches.iter().any(|b| !b.remote && b.name == from) {
                                source = Some(from.to_string());
                                evidence = Some(msg.to_string());
                            }
                        }
                    }
                    break;
                }
            }
        }
        for b in &mut branches {
            b.current = !b.remote && branch.as_deref() == Some(&b.name);
            b.points_at_head = head_oid.as_deref() == Some(&b.oid);
            b.contains_head = contains.contains(&b.reference);
            b.reflog_source = !b.remote && source.as_deref() == Some(&b.name);
            if b.remote {
                b.suggested_local = remotes
                    .iter()
                    .filter_map(|r| {
                        b.name
                            .strip_prefix(&format!("{r}/"))
                            .map(|name| (r.len(), name))
                    })
                    .max_by_key(|(len, _)| *len)
                    .map(|(_, n)| n.to_string());
            }
        }
        Ok(BranchListing {
            branches,
            reflog_evidence: evidence,
        })
    }
    pub fn history(&mut self, root: &Path, offset: usize) -> Result<CommitPage, String> {
        let (_, head_oid) = self.version_head(root)?;
        if offset > 1_000_000 {
            return Err("History offset is too large".into());
        }
        let skip = format!("--skip={offset}");
        let mut args = vec![
            "log",
            "--all",
            "--topo-order",
            "--no-show-signature",
            "--no-notes",
            "-z",
            LOG_FORMAT,
            "--max-count=51",
            &skip,
        ];
        if head_oid.is_some() {
            args.push("HEAD");
        }
        args.push("--");
        let data = self.checked(root, &args, false)?;
        let mut commits = parse_commits(&data)?;
        let next_offset = (commits.len() > 50).then_some(offset + 50);
        commits.truncate(50);
        Ok(CommitPage {
            commits,
            next_offset,
        })
    }
    fn exact_commit(&mut self, root: &Path, oid: &str) -> Result<String, String> {
        if !valid_oid(oid) {
            return Err("Expected a commit object ID".into());
        }
        let spec = format!("{oid}^{{commit}}");
        let data = self.checked(
            root,
            &["rev-parse", "--verify", "--end-of-options", &spec],
            false,
        )?;
        let resolved = utf8(&data)?.trim();
        if !resolved.eq_ignore_ascii_case(oid) {
            return Err("Expected full commit object ID".into());
        }
        Ok(resolved.to_string())
    }
    pub fn resolve_commit(&mut self, root: &Path, input: &str) -> Result<CommitInfo, String> {
        self.validate(root)?;
        let query = input.trim();
        if query.is_empty() {
            return Err("Enter a commit hash or branch name.".into());
        }
        let refs = self.refs(root)?;
        let matches: Vec<_> = refs
            .iter()
            .filter(|b| b.reference == query || b.name == query)
            .collect();
        let mut candidates = HashSet::new();
        if matches.len() > 1 {
            return Err("Ambiguous branch name; use refs/heads/... or refs/remotes/...".into());
        }
        if let Some(b) = matches.first() {
            candidates.insert(b.oid.clone());
        }
        if valid_oid(query) && query.len() >= 4 {
            let arg = format!("--disambiguate={}", query.to_ascii_lowercase());
            let data = self.checked(root, &["rev-parse", &arg], false)?;
            let objects: Vec<_> = utf8(&data)?.lines().collect();
            if objects.len() > 1 {
                return Err("Ambiguous object hash; enter more digits.".into());
            }
            if let Some(oid) = objects.first() {
                candidates.insert((*oid).into());
            }
        }
        if candidates.len() > 1 {
            return Err("Ambiguous hash and branch name; use a full reference or hash.".into());
        }
        let oid = candidates.into_iter().next().ok_or(
            "Commit or branch not found (hash prefixes need at least four hexadecimal digits).",
        )?;
        let oid = self.exact_commit(root, &oid)?;
        let data = self.checked(
            root,
            &[
                "log",
                "-1",
                "--no-show-signature",
                "--no-notes",
                "-z",
                LOG_FORMAT,
                &oid,
                "--",
            ],
            false,
        )?;
        parse_commits(&data)?
            .into_iter()
            .next()
            .ok_or("Commit not found".into())
    }
    fn new_branch_name(&mut self, root: &Path, name: &str) -> Result<(), String> {
        if name.is_empty() || name.starts_with('-') || name.starts_with("@{-") {
            return Err("Enter a valid new branch name.".into());
        }
        let data = self.checked(root, &["check-ref-format", "--branch", name], false)?;
        if utf8(&data)?.trim_end_matches(['\r', '\n']) != name {
            return Err("Invalid branch name.".into());
        }
        Ok(())
    }
    pub fn switch_version(&mut self, root: &Path, request: &SwitchRequest) -> Result<(), String> {
        let s = self.status(root)?;
        self.ensure_normal(root)?;
        if s.branch != request.current_branch || s.oid != request.current_oid {
            return Err("HEAD changed; refresh and confirm again.".into());
        }
        if !s.changes.is_empty() {
            return Err("Switch requires a clean working tree (including untracked files).".into());
        }
        let oid = self.exact_commit(root, &request.oid)?;
        let refs: HashMap<_, _> = self
            .refs(root)?
            .into_iter()
            .map(|b| (b.reference.clone(), b))
            .collect();
        let mut args = vec!["switch", "--no-guess", "--no-recurse-submodules"];
        match request.mode.as_str() {
            "local" | "tracking" => {
                let reference = request.reference.as_deref().ok_or("Select a branch.")?;
                let b = refs
                    .get(reference)
                    .ok_or("Branch no longer exists; refresh.")?;
                if b.oid != oid {
                    return Err("Branch tip changed; refresh and confirm again.".into());
                }
                if request.mode == "local" && !b.remote {
                    args.extend(["--", b.name.as_str()]);
                } else if request.mode == "tracking" && b.remote {
                    let name = request
                        .name
                        .as_deref()
                        .ok_or("Enter a local branch name.")?;
                    self.new_branch_name(root, name)?;
                    args.extend(["--create", name, "--track", "--", reference]);
                } else {
                    return Err("Incorrect branch type.".into());
                }
            }
            "detach" => args.extend(["--detach", "--", oid.as_str()]),
            "create" => {
                let name = request.name.as_deref().ok_or("Enter a new branch name.")?;
                self.new_branch_name(root, name)?;
                args.extend(["--create", name, "--no-track", "--", oid.as_str()]);
            }
            _ => return Err("Unsupported switch mode.".into()),
        }
        self.checked(root, &args, true)?;
        Ok(())
    }
}
