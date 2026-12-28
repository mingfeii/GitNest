use super::{redact, utf8, Git, Log};
use std::collections::HashMap;
use std::{
    fs,
    io::{BufReader, Read},
    path::Path,
    process::Stdio,
    time::Instant,
};

const PATCH_LIMIT: usize = 512 * 1024;
const LIST_LIMIT: usize = 4 * 1024 * 1024;

#[derive(Clone, Debug)]
#[cfg_attr(
    feature = "desktop",
    derive(serde::Deserialize, serde::Serialize),
    serde(rename_all = "camelCase")
)]
pub struct DiffRequest {
    pub mode: String,
    pub left: String,
    pub right: String,
    pub parent: usize,
    pub ignore_whitespace: bool,
}
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(
    feature = "desktop",
    derive(serde::Deserialize, serde::Serialize),
    serde(rename_all = "camelCase")
)]
pub struct DiffFile {
    pub path: String,
    pub original_path: Option<String>,
    pub status: String,
    pub added: Option<u64>,
    pub deleted: Option<u64>,
    pub binary: bool,
}
#[derive(Clone, Debug)]
#[cfg_attr(
    feature = "desktop",
    derive(serde::Serialize),
    serde(rename_all = "camelCase")
)]
pub struct DiffListing {
    pub left: String,
    pub right: String,
    pub parents: Vec<String>,
    pub files: Vec<DiffFile>,
}
#[derive(Clone, Debug)]
#[cfg_attr(
    feature = "desktop",
    derive(serde::Serialize),
    serde(rename_all = "camelCase")
)]
pub struct DiffPreview {
    pub kind: String,
    pub text: String,
    pub message: String,
}

struct Spec {
    left: String,
    right: String,
    parents: Vec<String>,
    args: Vec<String>,
}
fn token<'a>(it: &mut impl Iterator<Item = &'a [u8]>) -> Result<&'a str, String> {
    let t = utf8(it.next().ok_or("Incomplete diff record")?)?;
    if t.is_empty() {
        return Err("Empty diff path/status".into());
    }
    Ok(t)
}
fn names(bytes: &[u8]) -> Result<Vec<DiffFile>, String> {
    let mut records = bytes.split(|b| *b == 0);
    let mut files = Vec::new();
    while let Some(raw) = records.next() {
        if raw.is_empty() {
            break;
        }
        let status = utf8(raw)?.to_string();
        let first = token(&mut records)?.to_string();
        let (path, original_path) = if status.starts_with('R') || status.starts_with('C') {
            (token(&mut records)?.into(), Some(first))
        } else {
            (first, None)
        };
        files.push(DiffFile {
            path,
            original_path,
            status,
            added: None,
            deleted: None,
            binary: false,
        });
    }
    Ok(files)
}
fn stats(bytes: &[u8], files: &mut [DiffFile]) -> Result<(), String> {
    let mut map: HashMap<_, _> = files
        .iter_mut()
        .map(|f| ((f.path.clone(), f.original_path.clone()), f))
        .collect();
    let mut records = bytes.split(|b| *b == 0);
    while let Some(raw) = records.next() {
        if raw.is_empty() {
            break;
        }
        let mut fields = utf8(raw)?.splitn(3, '\t');
        let a = fields.next().ok_or("Invalid numstat")?;
        let d = fields.next().ok_or("Invalid numstat")?;
        let path = fields.next().ok_or("Invalid numstat")?;
        let key = if path.is_empty() {
            let old = token(&mut records)?.to_string();
            (token(&mut records)?.to_string(), Some(old))
        } else {
            (path.to_string(), None)
        };
        if let Some(f) = map.get_mut(&key) {
            f.binary = a == "-" || d == "-";
            f.added = a.parse().ok();
            f.deleted = d.parse().ok();
        }
    }
    Ok(())
}
fn fallback(message: &str) -> DiffPreview {
    DiffPreview {
        kind: "summary".into(),
        text: String::new(),
        message: message.into(),
    }
}
impl Git {
    // Drain stderr concurrently; stop producing output once the cap is reached.
    // Do not put file contents into the operation log.
    fn diff_output(
        &mut self,
        root: &Path,
        args: &[&str],
        limit: usize,
    ) -> Result<Option<Vec<u8>>, String> {
        let start = Instant::now();
        let mut child = Self::command(root, args)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .stdin(Stdio::null())
            .spawn()
            .map_err(|e| e.to_string())?;
        let stderr = child.stderr.take().ok_or("Missing stderr")?;
        let drain = std::thread::spawn(move || {
            let mut reader = BufReader::new(stderr);
            let mut captured = Vec::new();
            let _ = reader.by_ref().take(4096).read_to_end(&mut captured);
            let _ = std::io::copy(&mut reader, &mut std::io::sink());
            captured
        });
        let mut stdout = Vec::new();
        let result = child
            .stdout
            .take()
            .ok_or("Missing stdout")?
            .take((limit + 1) as u64)
            .read_to_end(&mut stdout);
        let capped = stdout.len() > limit;
        if capped || result.is_err() {
            let _ = child.kill();
        }
        let exit = child.wait().map_err(|e| e.to_string())?;
        let err = drain.join().unwrap_or_default();
        let info = if capped {
            "[output limit reached]".into()
        } else {
            redact(&String::from_utf8_lossy(&err))
        };
        self.logs.push(Log {
            command: redact(&format!("git {}", args.join(" "))),
            exit_code: exit.code(),
            duration_ms: start.elapsed().as_millis() as u64,
            output: info.clone(),
        });
        result.map_err(|e| e.to_string())?;
        if capped {
            return Ok(None);
        }
        if !exit.success() {
            return Err(format!("Git diff failed: {info}"));
        }
        Ok(Some(stdout))
    }
    fn diff_spec(&mut self, root: &Path, request: &DiffRequest) -> Result<Spec, String> {
        self.validate(root)?;
        let mut args = vec!["diff".to_string()];
        let mut parents = Vec::new();
        let (left, right) = match request.mode.as_str() {
            "worktree" => ("Index".into(), "Working tree".into()),
            "staged" => {
                args.push("--cached".into());
                let s = self.status(root)?;
                (s.oid.unwrap_or_else(|| "Empty tree".into()), "Index".into())
            }
            "compare" => {
                let a = self.resolve_commit(root, &request.left)?.oid;
                let b = self.resolve_commit(root, &request.right)?.oid;
                args.extend([a.clone(), b.clone()]);
                (a, b)
            }
            "commit" => {
                let c = self.resolve_commit(root, &request.right)?;
                parents = c.parents;
                if parents.is_empty() {
                    args = vec![
                        "diff-tree".into(),
                        "--root".into(),
                        "-r".into(),
                        "--no-commit-id".into(),
                        c.oid.clone(),
                    ];
                    ("Empty tree".into(), c.oid)
                } else {
                    let p = parents
                        .get(request.parent)
                        .ok_or("Invalid parent selection")?
                        .clone();
                    args.extend([p.clone(), c.oid.clone()]);
                    (p, c.oid)
                }
            }
            _ => return Err("Unknown diff mode".into()),
        };
        args.extend(
            [
                "--no-ext-diff",
                "--no-textconv",
                "--no-color",
                "--find-renames",
                "--no-relative",
                "--ignore-submodules=none",
                "--submodule=short",
            ]
            .map(String::from),
        );
        if request.ignore_whitespace {
            args.push("--ignore-all-space".into());
        }
        Ok(Spec {
            left,
            right,
            parents,
            args,
        })
    }
    fn diff_run(
        &mut self,
        root: &Path,
        spec: &Spec,
        extra: &[&str],
        paths: &[&str],
        limit: usize,
    ) -> Result<Option<Vec<u8>>, String> {
        let mut args: Vec<&str> = spec.args.iter().map(String::as_str).collect();
        args.extend_from_slice(extra);
        args.push("--");
        args.extend_from_slice(paths);
        self.diff_output(root, &args, limit)
    }
    pub fn diff_list(&mut self, root: &Path, request: &DiffRequest) -> Result<DiffListing, String> {
        let spec = self.diff_spec(root, request)?;
        let raw = self
            .diff_run(root, &spec, &["--name-status", "-z"], &[], LIST_LIMIT)?
            .ok_or("Diff file list exceeds 4 MiB; use Git CLI")?;
        let mut files = names(&raw)?;
        let num = self
            .diff_run(root, &spec, &["--numstat", "-z"], &[], LIST_LIMIT)?
            .ok_or("Diff stats exceed 4 MiB")?;
        stats(&num, &mut files)?;
        if request.mode == "worktree" {
            for c in self
                .status(root)?
                .changes
                .into_iter()
                .filter(|c| c.untracked)
            {
                files.push(DiffFile {
                    path: c.path,
                    original_path: None,
                    status: "?".into(),
                    added: None,
                    deleted: None,
                    binary: false,
                });
            }
        }
        if files.len() > 5000 {
            return Err(
                "More than 5000 changed files; narrow the comparison or use Git CLI".into(),
            );
        }
        Ok(DiffListing {
            left: spec.left,
            right: spec.right,
            parents: spec.parents,
            files,
        })
    }
    pub fn diff_preview(
        &mut self,
        root: &Path,
        request: &DiffRequest,
        left: &str,
        right: &str,
        file: &DiffFile,
    ) -> Result<DiffPreview, String> {
        let listing = self.diff_list(root, request)?;
        if listing.left != left || listing.right != right {
            return Err("Diff endpoints changed; refresh the comparison".into());
        }
        let current = listing
            .files
            .iter()
            .find(|f| {
                f.path == file.path
                    && f.original_path == file.original_path
                    && f.status == file.status
            })
            .ok_or("File changed or no longer belongs to comparison; refresh")?;
        if current.status == "U" {
            return Ok(fallback(
                "Unmerged file; use Git CLI to inspect the conflict.",
            ));
        }
        if current.binary {
            return Ok(fallback(
                "Binary file: only change status/statistics available.",
            ));
        }
        if current.status == "?" {
            // Only paths returned by Git status; never follow a symlink or read outside repository.
            let path = root.join(&current.path);
            let meta = fs::symlink_metadata(&path).map_err(|e| e.to_string())?;
            if !meta.is_file() || meta.file_type().is_symlink() {
                return Ok(fallback("Not a regular file; preview unavailable."));
            }
            let canonical = path.canonicalize().map_err(|e| e.to_string())?;
            if !canonical.starts_with(root.canonicalize().map_err(|e| e.to_string())?) {
                return Err("Path escapes repository".into());
            }
            let mut bytes = Vec::new();
            fs::File::open(canonical)
                .map_err(|e| e.to_string())?
                .take((PATCH_LIMIT + 1) as u64)
                .read_to_end(&mut bytes)
                .map_err(|e| e.to_string())?;
            if bytes.len() > PATCH_LIMIT {
                return Ok(fallback("Untracked file exceeds 512 KiB preview limit."));
            }
            if bytes.contains(&0) {
                return Ok(fallback("Binary file; preview unavailable."));
            }
            return Ok(match String::from_utf8(bytes) {
                Ok(text) => DiffPreview {
                    kind: "untracked".into(),
                    text,
                    message: "Untracked file content (not a Git patch).".into(),
                },
                Err(_) => fallback("Non-UTF-8 file; preview unavailable."),
            });
        }
        // Pin resolved refs when obtaining the patch rather than consulting movable branches again.
        let mut pinned = request.clone();
        if request.mode == "compare" {
            pinned.left = listing.left;
            pinned.right = listing.right;
        } else if request.mode == "commit" {
            pinned.right = listing.right;
        }
        let spec = self.diff_spec(root, &pinned)?;
        if spec.left != left || spec.right != right {
            return Err("Diff endpoints changed; refresh".into());
        }
        let mut paths = vec![current.path.as_str()];
        if let Some(old) = &current.original_path {
            paths.push(old);
        }
        let Some(bytes) = self.diff_run(
            root,
            &spec,
            &[
                "--patch",
                "--unified=3",
                "--src-prefix=a/",
                "--dst-prefix=b/",
            ],
            &paths,
            PATCH_LIMIT,
        )?
        else {
            return Ok(fallback(
                "Patch exceeds 512 KiB preview limit; use Git CLI.",
            ));
        };
        if bytes.contains(&0) {
            return Ok(fallback("Binary or non-text patch; preview unavailable."));
        }
        if bytes.iter().filter(|&&b| b == b'\n').count() > 10000 {
            return Ok(fallback("Patch exceeds 10000 lines; use Git CLI."));
        }
        Ok(match String::from_utf8(bytes) {
            Ok(text) => DiffPreview {
                kind: "patch".into(),
                text,
                message: String::new(),
            },
            Err(_) => fallback("Non-UTF-8 patch; preview unavailable."),
        })
    }
}
