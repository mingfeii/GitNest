use super::{redact, utf8, Change, Git, Status};
use std::{
    collections::HashSet,
    hash::{Hash, Hasher},
    path::Path,
};

#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(
    feature = "desktop",
    derive(serde::Serialize, serde::Deserialize),
    serde(rename_all = "camelCase")
)]
pub struct DetachedTarget {
    pub reference: String,
    pub remote: String,
    pub destination: String,
    pub oid: String,
    pub direct: bool,
}
#[derive(Clone, Debug)]
#[cfg_attr(
    feature = "desktop",
    derive(serde::Serialize),
    serde(rename_all = "camelCase")
)]
pub struct DetachedPlan {
    pub target: DetachedTarget,
    pub head: String,
    pub urls: Vec<String>,
    pub changes: Vec<Change>,
    pub outgoing: usize,
    pub fingerprint: String,
}
#[derive(Clone, Debug)]
#[cfg_attr(
    feature = "desktop",
    derive(serde::Serialize),
    serde(rename_all = "camelCase")
)]
pub struct DetachedResult {
    pub oid: String,
    pub remote: String,
    pub destination: String,
    pub committed: bool,
    pub pushed: bool,
    pub verified: bool,
    pub warning: Option<String>,
}
fn detached_head(s: &Status) -> Result<&str, String> {
    if s.branch.is_some() {
        return Err("This operation requires Detached HEAD.".into());
    }
    s.oid
        .as_deref()
        .ok_or("Detached HEAD has no commit.".into())
}
fn validate_changes(s: &Status) -> Result<(), String> {
    if s.changes.iter().any(|c| c.conflict) {
        return Err("Resolve conflicts before publishing Detached HEAD.".into());
    }
    if s.changes
        .iter()
        .any(|c| c.submodule || c.path.ends_with('/'))
    {
        return Err("Nested submodule changes or embedded repositories require separate handling. Publish the child first and inspect gitlinks separately.".into());
    }
    Ok(())
}
impl Git {
    // Only existing local tracking refs whose tips are equal to or ancestors of HEAD.
    // A branch name is never inferred uniquely; the user must choose one explicitly.
    pub fn detached_targets(&mut self, root: &Path) -> Result<Vec<DetachedTarget>, String> {
        let s = self.status(root)?;
        let head = detached_head(&s)?;
        self.detached_targets_for(root, &s, head)
    }
    fn detached_targets_for(
        &mut self,
        root: &Path,
        s: &Status,
        head: &str,
    ) -> Result<Vec<DetachedTarget>, String> {
        let bytes = self.checked(
            root,
            &[
                "for-each-ref",
                "--merged",
                head,
                "--format=%(refname)%00%(objectname)%00%(symref)",
                "refs/remotes/",
            ],
            false,
        )?;
        let mut targets = Vec::new();
        for line in utf8(&bytes)?.lines() {
            let fields: Vec<_> = line.split('\0').collect();
            if fields.len() != 3 {
                return Err("Invalid remote tracking reference.".into());
            }
            if !fields[2].is_empty() {
                continue;
            }
            let Some(name) = fields[0].strip_prefix("refs/remotes/") else {
                continue;
            };
            let Some((remote, branch)) = s
                .remotes
                .iter()
                .filter_map(|r| name.strip_prefix(&format!("{r}/")).map(|b| (r, b)))
                .max_by_key(|(r, _)| r.len())
            else {
                continue;
            };
            if branch.is_empty() || remote.starts_with('-') {
                continue;
            }
            targets.push(DetachedTarget {
                reference: fields[0].into(),
                remote: remote.clone(),
                destination: format!("refs/heads/{branch}"),
                oid: fields[1].into(),
                direct: fields[1] == head,
            });
        }
        targets.sort_by(|a, b| b.direct.cmp(&a.direct).then(a.reference.cmp(&b.reference)));
        Ok(targets)
    }
    fn detached_remote_url(
        &mut self,
        root: &Path,
        target: &DetachedTarget,
    ) -> Result<String, String> {
        let fetch = self.checked(root, &["remote", "get-url", "--all", &target.remote], false)?;
        let push = self.checked(
            root,
            &["remote", "get-url", "--push", "--all", &target.remote],
            false,
        )?;
        let fetch: Vec<_> = utf8(&fetch)?.lines().collect();
        let push: Vec<_> = utf8(&push)?.lines().collect();
        if fetch.len() != 1 || push.len() != 1 || fetch[0] != push[0] {
            return Err("Detached publish requires a single identical fetch/push URL; use terminal for other remote configurations.".into());
        }
        Ok(push[0].into())
    }
    fn detached_remote_tip(
        &mut self,
        root: &Path,
        target: &DetachedTarget,
    ) -> Result<String, String> {
        let bytes = self.checked(
            root,
            &[
                "ls-remote",
                "--refs",
                "--heads",
                "--",
                &target.remote,
                &target.destination,
            ],
            false,
        )?;
        let mut matches = utf8(&bytes)?
            .lines()
            .filter_map(|line| line.split_once('\t'))
            .filter(|(_, r)| *r == target.destination);
        let (oid, _) = matches
            .next()
            .ok_or("Target branch does not exist on the remote. Fetch and refresh.")?;
        if matches.next().is_some()
            || !matches!(oid.len(), 40 | 64)
            || !oid.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Err("Invalid remote branch OID.".into());
        }
        Ok(oid.into())
    }
    pub fn detached_plan(&mut self, root: &Path, reference: &str) -> Result<DetachedPlan, String> {
        let s = self.status(root)?;
        self.ensure_normal(root)?;
        let head = detached_head(&s)?.to_string();
        validate_changes(&s)?;
        let target=self.detached_targets_for(root,&s,&head)?.into_iter().find(|t|t.reference==reference)
            .ok_or("Selected remote branch does not point to HEAD or an ancestor. Fetch and inspect the branch; no automatic merge/rebase.")?;
        let url = self.detached_remote_url(root, &target)?;
        if self.detached_remote_tip(root, &target)? != target.oid {
            return Err(
                "Remote branch changed since the last Fetch. Fetch and inspect before publishing."
                    .into(),
            );
        }
        let range = format!("{}..{}", target.oid, head);
        let count = self.checked(root, &["rev-list", "--count", &range], false)?;
        let outgoing = utf8(&count)?
            .trim()
            .parse::<usize>()
            .map_err(|_| "Invalid outgoing commit count")?;
        if s.changes.is_empty() && outgoing == 0 {
            return Err("No changes or outgoing commits to publish.".into());
        }
        let mut hash = std::collections::hash_map::DefaultHasher::new();
        format!("{:?}", target).hash(&mut hash);
        head.hash(&mut hash);
        url.hash(&mut hash);
        s.index_snapshot.hash(&mut hash);
        format!("{:?}", s.changes).hash(&mut hash);
        outgoing.hash(&mut hash);
        Ok(DetachedPlan {
            target,
            head,
            urls: vec![redact(&url)],
            changes: s.changes,
            outgoing,
            fingerprint: format!("{:016x}", hash.finish()),
        })
    }
    pub fn publish_detached(
        &mut self,
        root: &Path,
        reference: &str,
        fingerprint: &str,
        message: &str,
    ) -> Result<DetachedResult, String> {
        let plan = self.detached_plan(root, reference)?;
        if plan.fingerprint != fingerprint {
            return Err("HEAD, remote or file status changed; preview again.".into());
        }
        let expected_url = self.detached_remote_url(root, &plan.target)?;
        let mut oid = plan.head.clone();
        let mut committed = false;
        let allowed: HashSet<_> = plan
            .changes
            .iter()
            .flat_map(|c| std::iter::once(c.path.as_str()).chain(c.original_path.as_deref()))
            .collect();
        if !plan.changes.is_empty() {
            if message.trim().is_empty() {
                return Err("Commit message cannot be empty.".into());
            }
            let paths: Vec<_> = plan
                .changes
                .iter()
                .filter(|c| c.unstaged())
                .map(|c| c.path.clone())
                .collect();
            if !paths.is_empty() {
                self.stage(root, &paths, false)?;
            }
            let staged = self.status(root)?;
            self.ensure_normal(root)?;
            if detached_head(&staged)? != plan.head {
                return Err("HEAD changed during staging; inspect the index.".into());
            }
            validate_changes(&staged)?;
            if staged.changes.iter().any(|c| {
                c.unstaged()
                    || !allowed.contains(c.path.as_str())
                    || c.original_path
                        .as_deref()
                        .is_some_and(|p| !allowed.contains(p))
            }) {
                return Err("File status changed during staging. No commit or push performed; inspect the index.".into());
            }
            if !staged.changes.iter().any(Change::staged) {
                return Err("No staged changes after staging; inspect working tree.".into());
            }
            self.checked(root, &["commit", "-m", message], true)?;
            committed = true;
            let now = self
                .status(root)
                .map_err(|e| format!("Local commit created; cannot verify HEAD: {e}"))?;
            oid = detached_head(&now)
                .map_err(|e| format!("Local commit created; {e}"))?
                .into();
            if !now.changes.is_empty() {
                return Ok(DetachedResult{oid,remote:plan.target.remote,destination:plan.target.destination,committed,pushed:false,verified:false,warning:Some("Local commit created, but worktree is not clean. No push performed; inspect files.".into())});
            }
        }
        let mut result = DetachedResult {
            oid: oid.clone(),
            remote: plan.target.remote.clone(),
            destination: plan.target.destination.clone(),
            committed,
            pushed: false,
            verified: false,
            warning: None,
        };
        let attempt = (|| -> Result<(), String> {
            let current = self.status(root)?;
            self.ensure_normal(root)?;
            if committed {
                let parents =
                    self.checked(root, &["rev-list", "--parents", "-n", "1", &oid], false)?;
                let expected = format!("{oid} {}", plan.head);
                if utf8(&parents)?.trim() != expected {
                    return Err(
                        "New commit parent differs from the confirmed HEAD; no push performed."
                            .into(),
                    );
                }
                let files = self.checked(
                    root,
                    &[
                        "diff-tree",
                        "--no-commit-id",
                        "--name-only",
                        "--no-renames",
                        "-r",
                        "-z",
                        &plan.head,
                        &oid,
                        "--",
                    ],
                    false,
                )?;
                for path in files.split(|b| *b == 0).filter(|p| !p.is_empty()) {
                    if !allowed.contains(utf8(path)?) {
                        return Err(
                            "New commit contains an unconfirmed path; no push performed.".into(),
                        );
                    }
                }
            }
            if detached_head(&current)? != oid || !current.changes.is_empty() {
                return Err("HEAD or worktree changed; no push performed.".into());
            }
            // Recheck the exact remote branch and the actual ancestry before the normal non-force push.
            let url = self.detached_remote_url(root, &plan.target)?;
            if url != expected_url {
                return Err("Remote URL changed; no push performed.".into());
            }
            if self.detached_remote_tip(root, &plan.target)? != plan.target.oid {
                return Err("Remote branch moved; no push performed. Fetch and inspect.".into());
            }
            self.checked(
                root,
                &["merge-base", "--is-ancestor", &plan.target.oid, &oid],
                false,
            )?;
            let refspec = format!("{oid}:{}", plan.target.destination);
            let mirror = format!("remote.{}.mirror=false", plan.target.remote);
            self.checked(
                root,
                &[
                    "-c",
                    &mirror,
                    "-c",
                    "push.followTags=false",
                    "-c",
                    "push.recurseSubmodules=no",
                    "push",
                    "--no-follow-tags",
                    "--no-recurse-submodules",
                    "--",
                    &plan.target.remote,
                    &refspec,
                ],
                true,
            )?;
            result.pushed = true;
            let tip = self.detached_remote_tip(root, &plan.target)?;
            if tip != oid {
                return Err("Push returned success but remote branch no longer matches this commit; Fetch and inspect.".into());
            }
            result.verified = true;
            Ok(())
        })();
        if let Err(e) = attempt {
            result.warning = Some(e);
        }
        Ok(result)
    }
}
