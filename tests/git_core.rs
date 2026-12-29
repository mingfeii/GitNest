#[path = "../src-tauri/src/git.rs"]
mod git;
use git::{parse_status, redact, Git};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

fn fixture_base() -> PathBuf {
    std::env::var_os("GITNEST_FIXTURE_BASE")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
}
struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        let n = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let seq = NEXT.fetch_add(1, Ordering::Relaxed);
        let root = fixture_base().join(format!("gitnest-fixture-{}-{n}-{seq}", std::process::id()));
        fs::create_dir(&root).unwrap();
        Self(root)
    }
    fn dir(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}
// Retain fixture on failure, remove only this test-owned unique directory on success.
impl Drop for Fixture {
    fn drop(&mut self) {
        if std::thread::panicking() {
            eprintln!("Fixture retained: {}", self.0.display());
            return;
        }
        let canonical = self.0.canonicalize().unwrap();
        let temp = fixture_base().canonicalize().unwrap();
        assert!(
            canonical.starts_with(&temp)
                && canonical
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .starts_with("gitnest-fixture-")
        );
        // Git packs can be read-only on Windows. Clear flags only inside this
        // validated, test-owned directory and never follow reparse points.
        #[cfg(windows)]
        fn clear_readonly(path: &Path) -> std::io::Result<()> {
            use std::os::windows::fs::MetadataExt;
            let meta = fs::symlink_metadata(path)?;
            if meta.file_attributes() & 0x400 != 0 {
                return Ok(());
            }
            let mut permissions = meta.permissions();
            if permissions.readonly() {
                permissions.set_readonly(false);
                fs::set_permissions(path, permissions)?;
            }
            if meta.is_dir() {
                for child in fs::read_dir(path)? {
                    clear_readonly(&child?.path())?;
                }
            }
            Ok(())
        }
        #[cfg(windows)]
        if let Err(e) = clear_readonly(&canonical) {
            eprintln!("Fixture cleanup warning: {e}");
        }
        if let Err(e) = fs::remove_dir_all(&canonical) {
            eprintln!("Fixture cleanup warning: {}: {e}", canonical.display());
        }
    }
}
fn cmd(root: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .current_dir(root)
        .args(args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap().trim().into()
}
fn identity(root: &Path) {
    cmd(root, &["config", "user.name", "GitNest test"]);
    cmd(
        root,
        &["config", "user.email", "gitnest-test@example.invalid"],
    );
    cmd(root, &["config", "commit.gpgsign", "false"]);
    cmd(root, &["config", "core.hooksPath", ".git/no-hooks"]);
}
fn commit(git: &mut Git, root: &Path, message: &str) {
    let s = git.status(root).unwrap();
    git.commit(
        root,
        message,
        s.branch.as_deref().unwrap(),
        s.oid.as_deref(),
        &s.index_snapshot,
    )
    .unwrap();
}
#[test]
fn parse_rename_and_conflict() {
    assert_eq!(
        redact("https://host/repo?token=secret#secret"),
        "https://host/repo[redacted query/fragment]"
    );
    let data=b"# branch.oid abc\0# branch.head main\0# branch.upstream origin/main\0# branch.ab +2 -3\x002 R. N... 100644 100644 100644 a b R100 new name.sv\0old name.sv\0u UU N... 100644 100644 100644 100644 a b c conflict.sv\0? -file [x].sv\0";
    let s = parse_status(data).unwrap();
    assert_eq!(s.ahead, Some(2));
    assert_eq!(s.behind, Some(3));
    assert_eq!(s.changes[0].original_path.as_deref(), Some("old name.sv"));
    assert!(s.changes[0].staged());
    assert!(s.changes[1].conflict);
    assert!(s.changes[2].untracked);
    assert!(parse_status(b"? \xff\0").is_err());
    assert_eq!(
        redact("https://user:token@example.com/repo"),
        "https://[redacted]@example.com/repo"
    );
}
#[test]
fn real_git_workflow() {
    let f = Fixture::new();
    let local = f.dir("local repo");
    let bare = f.dir("remote.git");
    let peer = f.dir("peer repo");
    fs::create_dir(&local).unwrap();
    cmd(&local, &["init", "-b", "main"]);
    identity(&local);
    cmd(
        &f.0,
        &["init", "--bare", "-b", "main", bare.to_str().unwrap()],
    );
    let direct = std::env::var_os("GITNEST_FIXTURE_EXT").is_some();
    let url = if direct {
        cmd(&local, &["config", "protocol.ext.allow", "always"]);
        format!(
            "ext::git %s {}",
            bare.to_str()
                .unwrap()
                .replace('\\', "/")
                .replace('%', "%%")
                .replace(' ', "% ")
        )
    } else {
        bare.to_str().unwrap().to_string()
    };
    cmd(&local, &["remote", "add", "origin", &url]);
    let mut g = Git::new();
    let root = g.root(&local).unwrap();
    assert_eq!(g.status(&root).unwrap().oid, None);
    let paths = vec![
        "rtl [a].sv".to_string(),
        "rtl a.sv".to_string(),
        "-控制.sv".to_string(),
    ];
    for p in &paths {
        fs::write(root.join(p), "module x; endmodule\n").unwrap();
    }
    assert_eq!(g.status(&root).unwrap().changes.len(), 3);
    g.stage(&root, &paths[..1], false).unwrap();
    let s = g.status(&root).unwrap();
    assert_eq!(s.changes.iter().filter(|c| c.staged()).count(), 1);
    g.stage(&root, &paths[..1], true).unwrap();
    assert_eq!(
        g.status(&root)
            .unwrap()
            .changes
            .iter()
            .filter(|c| c.staged())
            .count(),
        0
    );
    g.stage(&root, &paths, false).unwrap();
    let snapshot = g.status(&root).unwrap();
    fs::write(root.join(&paths[0]), "changed\n").unwrap();
    g.stage(&root, &paths[..1], false).unwrap();
    assert!(g
        .commit(&root, "stale", "main", None, &snapshot.index_snapshot)
        .is_err());
    commit(&mut g, &root, "initial RTL");
    let initial = g.status(&root).unwrap().oid.unwrap();
    assert!(g
        .stage(&root, &["not a changed path".into()], false)
        .is_err());
    let target = g.push_target(&root, "origin").unwrap();
    assert!(target.set_upstream);
    assert_eq!(target.destination, "refs/heads/main");
    g.push(&root, &target, &initial).unwrap();
    let s = g.status(&root).unwrap();
    assert_eq!(s.upstream_remote.as_deref(), Some("origin"));
    assert_eq!(s.upstream_ref.as_deref(), Some("refs/heads/main"));
    assert_eq!(cmd(&bare, &["rev-parse", "main"]), initial);
    // Normal unstage keeps worktree modification.
    fs::write(root.join(&paths[0]), "local edit\n").unwrap();
    g.stage(&root, &paths[..1], false).unwrap();
    g.stage(&root, &paths[..1], true).unwrap();
    assert_eq!(
        fs::read_to_string(root.join(&paths[0])).unwrap(),
        "local edit\n"
    );
    assert!(g
        .pull(&root, "main", "origin", "refs/heads/main", &initial)
        .is_err());
    // Restore fixture only, then test staged rename path parsing and both paths unstage.
    cmd(&root, &["restore", "--", &paths[0]]);
    cmd(&root, &["mv", "--", &paths[1], "renamed file.sv"]);
    let s = g.status(&root).unwrap();
    assert!(s
        .changes
        .iter()
        .any(|c| c.original_path.as_deref() == Some(&paths[1])));
    g.stage(&root, &["renamed file.sv".into()], true).unwrap();
    assert_eq!(
        g.status(&root)
            .unwrap()
            .changes
            .iter()
            .filter(|c| c.staged())
            .count(),
        0
    );
    // Reset only fixture manually to a clean state.
    fs::rename(root.join("renamed file.sv"), root.join(&paths[1])).unwrap();
    assert!(g.status(&root).unwrap().changes.is_empty());
    if direct {
        cmd(
            &f.0,
            &[
                "-c",
                "protocol.ext.allow=always",
                "clone",
                &url,
                peer.to_str().unwrap(),
            ],
        );
        cmd(&peer, &["config", "protocol.ext.allow", "always"]);
    } else {
        cmd(
            &f.0,
            &["clone", bare.to_str().unwrap(), peer.to_str().unwrap()],
        );
    }
    identity(&peer);
    fs::write(peer.join("peer.sv"), "remote commit\n").unwrap();
    cmd(&peer, &["add", "--", "peer.sv"]);
    cmd(&peer, &["commit", "-m", "remote edit"]);
    cmd(&peer, &["push", "origin", "main"]);
    g.fetch(&root, "origin").unwrap();
    assert_eq!(g.status(&root).unwrap().behind, Some(1));
    g.pull(&root, "main", "origin", "refs/heads/main", &initial)
        .unwrap();
    assert!(root.join("peer.sv").exists());
    // Diverge and ensure pull cannot merge/rebase.
    fs::write(root.join("local.sv"), "local commit\n").unwrap();
    g.stage(&root, &["local.sv".into()], false).unwrap();
    commit(&mut g, &root, "local divergence");
    let local_oid = g.status(&root).unwrap().oid.unwrap();
    fs::write(peer.join("other.sv"), "remote divergence\n").unwrap();
    cmd(&peer, &["add", "--", "other.sv"]);
    cmd(&peer, &["commit", "-m", "remote divergence"]);
    cmd(&peer, &["push", "origin", "main"]);
    assert!(g
        .pull(&root, "main", "origin", "refs/heads/main", &local_oid)
        .is_err());
    assert_eq!(g.status(&root).unwrap().oid.unwrap(), local_oid);
    let p = g.push_target(&root, "origin").unwrap();
    assert!(!p.set_upstream);
    assert!(g.push(&root, &p, &local_oid).is_err());
    assert!(g.logs.iter().any(|l| l.exit_code.is_some_and(|c| c != 0)));
    assert!(g
        .logs
        .iter()
        .any(|l| l.command.contains("push") && l.exit_code == Some(0)));
    assert!(g.logs.iter().any(|l| !l.output.is_empty()));
    let _duration_total: u64 = g.logs.iter().map(|l| l.duration_ms).sum();
    cmd(&root, &["switch", "--detach", &initial]);
    assert!(g.status(&root).unwrap().branch.is_none());
    assert!(g.push_target(&root, "origin").is_err());
    assert!(g.fetch(&root, "--all").is_err());
}

#[test]
fn real_conflict_and_worktree_root() {
    let f = Fixture::new();
    let local = f.dir("work");
    fs::create_dir(&local).unwrap();
    cmd(&local, &["init", "-b", "main"]);
    identity(&local);
    let mut g = Git::new();
    let root = g.root(&local).unwrap();
    fs::create_dir(root.join("rtl")).unwrap();
    assert_eq!(g.root(&root.join("rtl")).unwrap(), root);
    assert!(g.root(&f.0).is_err());
    fs::write(root.join("rtl/test.sv"), "base\n").unwrap();
    g.stage(&root, &["rtl/test.sv".into()], false).unwrap();
    commit(&mut g, &root, "base");
    cmd(&root, &["switch", "-c", "side"]);
    fs::write(root.join("rtl/test.sv"), "side\n").unwrap();
    g.stage(&root, &["rtl/test.sv".into()], false).unwrap();
    commit(&mut g, &root, "side");
    cmd(&root, &["switch", "main"]);
    fs::write(root.join("rtl/test.sv"), "main\n").unwrap();
    g.stage(&root, &["rtl/test.sv".into()], false).unwrap();
    commit(&mut g, &root, "main");
    let merge = Command::new("git")
        .current_dir(&root)
        .args(["merge", "side"])
        .output()
        .unwrap();
    assert!(!merge.status.success());
    let s = g.status(&root).unwrap();
    assert!(s
        .changes
        .iter()
        .any(|c| c.conflict && c.path == "rtl/test.sv"));
    assert!(g.stage(&root, &["rtl/test.sv".into()], false).is_err());
    assert!(g
        .commit(
            &root,
            "conflict",
            "main",
            s.oid.as_deref(),
            &s.index_snapshot
        )
        .is_err());
    cmd(&root, &["merge", "--abort"]);
    let linked = f.dir("linked worktree");
    cmd(
        &root,
        &["worktree", "add", "-b", "linked", linked.to_str().unwrap()],
    );
    assert!(linked.join(".git").is_file());
    let linked_root = g.root(&linked).unwrap();
    assert_eq!(
        g.status(&linked_root).unwrap().branch.as_deref(),
        Some("linked")
    );
}

fn version_request(
    g: &mut Git,
    root: &Path,
    mode: &str,
    oid: &str,
    reference: Option<&str>,
    name: Option<&str>,
) -> git::SwitchRequest {
    let s = g.status(root).unwrap();
    git::SwitchRequest {
        mode: mode.into(),
        oid: oid.into(),
        reference: reference.map(str::to_string),
        name: name.map(str::to_string),
        current_branch: s.branch,
        current_oid: s.oid,
    }
}
#[test]
fn m2_versions_and_safe_switch() {
    let f = Fixture::new();
    let local = f.dir("versions");
    fs::create_dir(&local).unwrap();
    cmd(&local, &["init", "-b", "main", "--object-format=sha1"]);
    identity(&local);
    let mut g = Git::new();
    let root = g.root(&local).unwrap();
    assert!(g.versions(&root).unwrap().branches.is_empty());
    assert!(g.history(&root, 0).unwrap().commits.is_empty());
    assert!(g.resolve_commit(&root, "not-found").is_err());
    fs::write(root.join("base.sv"), "base\n").unwrap();
    g.stage(&root, &["base.sv".into()], false).unwrap();
    commit(&mut g, &root, "base");
    let base = g.status(&root).unwrap().oid.unwrap();
    cmd(&root, &["switch", "-c", "side"]);
    fs::write(root.join("side.sv"), "side\n").unwrap();
    g.stage(&root, &["side.sv".into()], false).unwrap();
    commit(&mut g, &root, "side RTL");
    let side = g.status(&root).unwrap().oid.unwrap();
    cmd(&root, &["branch", "also"]);
    cmd(&root, &["switch", "main"]);
    fs::write(root.join("main.sv"), "main\n").unwrap();
    g.stage(&root, &["main.sv".into()], false).unwrap();
    commit(&mut g, &root, "main RTL");
    cmd(&root, &["merge", "--no-ff", "-m", "merge side", "side"]);
    let main = g.status(&root).unwrap().oid.unwrap();
    assert_eq!(g.resolve_commit(&root, "main").unwrap().oid, main);
    assert_eq!(g.resolve_commit(&root, &side[..12]).unwrap().oid, side);
    assert_eq!(g.resolve_commit(&root, &side).unwrap().oid, side);
    assert!(g.resolve_commit(&root, "main~1").is_err());
    assert_eq!(g.status(&root).unwrap().oid.as_deref(), Some(main.as_str()));
    let page = g.history(&root, 0).unwrap();
    assert_eq!(page.commits.len(), 4);
    assert_eq!(
        page.commits
            .iter()
            .find(|c| c.oid == main)
            .unwrap()
            .parents
            .len(),
        2
    );
    // Known four-digit SHA-1 collision, deliberately loose objects, outside worktree.
    for i in [209, 238] {
        let p = f.dir(&format!("blob-{i}"));
        fs::write(&p, format!("m2 collision fixture {i}\n")).unwrap();
        let oid = cmd(
            &root,
            &["hash-object", "-w", "--no-filters", p.to_str().unwrap()],
        );
        assert!(oid.starts_with("8468"));
    }
    assert!(g
        .resolve_commit(&root, "8468")
        .unwrap_err()
        .contains("Ambiguous"));
    cmd(
        &root,
        &[
            "remote",
            "add",
            "origin",
            f.dir("bare.git").to_str().unwrap(),
        ],
    );
    cmd(&root, &["update-ref", "refs/remotes/origin/feature", &side]);
    cmd(
        &root,
        &[
            "symbolic-ref",
            "refs/remotes/origin/HEAD",
            "refs/remotes/origin/feature",
        ],
    );
    let refs = g.versions(&root).unwrap().branches;
    assert!(refs.iter().any(|b| b.name == "main" && b.current));
    assert!(refs.iter().any(|b| b.name == "origin/feature"
        && b.remote
        && b.suggested_local.as_deref() == Some("feature")));
    assert!(!refs.iter().any(|b| b.name == "origin/HEAD"));
    let local_req = version_request(&mut g, &root, "local", &side, Some("refs/heads/side"), None);
    fs::write(root.join("dirty.sv"), "dirty\n").unwrap();
    assert!(g.switch_version(&root, &local_req).is_err());
    assert_eq!(g.status(&root).unwrap().oid.as_deref(), Some(main.as_str()));
    fs::remove_file(root.join("dirty.sv")).unwrap();
    g.switch_version(&root, &local_req).unwrap();
    assert_eq!(g.status(&root).unwrap().branch.as_deref(), Some("side"));
    let detach = version_request(&mut g, &root, "detach", &side, None, None);
    g.switch_version(&root, &detach).unwrap();
    let listing = g.versions(&root).unwrap();
    assert!(listing
        .branches
        .iter()
        .any(|b| b.name == "side" && b.points_at_head && b.reflog_source));
    assert!(listing
        .branches
        .iter()
        .any(|b| b.name == "also" && b.points_at_head));
    assert!(listing
        .branches
        .iter()
        .any(|b| b.name == "main" && b.contains_head && !b.points_at_head));
    assert!(listing.reflog_evidence.is_some());
    let new = version_request(&mut g, &root, "create", &base, None, Some("debug/old"));
    g.switch_version(&root, &new).unwrap();
    assert_eq!(
        g.status(&root).unwrap().branch.as_deref(),
        Some("debug/old")
    );
    assert_eq!(g.status(&root).unwrap().oid.as_deref(), Some(base.as_str()));
    assert!(g.switch_version(&root, &new).is_err()); // stale HEAD
    let track = version_request(
        &mut g,
        &root,
        "tracking",
        &side,
        Some("refs/remotes/origin/feature"),
        Some("feature"),
    );
    g.switch_version(&root, &track).unwrap();
    let s = g.status(&root).unwrap();
    assert_eq!(s.branch.as_deref(), Some("feature"));
    assert_eq!(s.upstream.as_deref(), Some("origin/feature"));
    let stale = version_request(
        &mut g,
        &root,
        "local",
        &base,
        Some("refs/heads/debug/old"),
        None,
    );
    cmd(&root, &["branch", "-f", "debug/old", &main]);
    assert!(g
        .switch_version(&root, &stale)
        .unwrap_err()
        .contains("tip changed"));
    let bad = version_request(&mut g, &root, "create", &side, None, Some("--force"));
    assert!(g.switch_version(&root, &bad).is_err());
    let linked = f.dir("linked version");
    cmd(
        &root,
        &["worktree", "add", linked.to_str().unwrap(), "main"],
    );
    let occupied = version_request(&mut g, &root, "local", &main, Some("refs/heads/main"), None);
    assert!(g.switch_version(&root, &occupied).is_err());
    assert_eq!(g.status(&root).unwrap().branch.as_deref(), Some("feature"));
}
#[test]
fn m2_history_pages() {
    let f = Fixture::new();
    let local = f.dir("history");
    fs::create_dir(&local).unwrap();
    cmd(&local, &["init", "-b", "main"]);
    identity(&local);
    for i in 0..52 {
        cmd(
            &local,
            &["commit", "--allow-empty", "-m", &format!("commit {i}")],
        );
    }
    let mut g = Git::new();
    let root = g.root(&local).unwrap();
    let first = g.history(&root, 0).unwrap();
    assert_eq!(first.commits.len(), 50);
    assert_eq!(first.next_offset, Some(50));
    let second = g.history(&root, 50).unwrap();
    assert_eq!(second.commits.len(), 2);
    assert_eq!(second.next_offset, None);
    assert!(!first
        .commits
        .iter()
        .any(|c| second.commits.iter().any(|d| d.oid == c.oid)));
}

fn test_repo(f: &Fixture, name: &str) -> PathBuf {
    let p = f.dir(name);
    fs::create_dir(&p).unwrap();
    cmd(&p, &["init", "-b", "main"]);
    identity(&p);
    p
}
fn fixture_commit_file(repo: &Path, name: &str, contents: &str, message: &str) -> String {
    fs::write(repo.join(name), contents).unwrap();
    cmd(repo, &["add", "--", name]);
    cmd(repo, &["commit", "-m", message]);
    cmd(repo, &["rev-parse", "HEAD"])
}
fn fixture_gitlink(repo: &Path, name: &str, path: &str, url: &Path, oid: &str) {
    cmd(
        repo,
        &[
            "config",
            "-f",
            ".gitmodules",
            &format!("submodule.{name}.path"),
            path,
        ],
    );
    let local_url = url.to_str().unwrap().replace('\\', "/");
    let transport = if std::env::var_os("GITNEST_FIXTURE_EXT").is_some() {
        format!(
            "ext::git %s {}",
            local_url.replace('%', "%%").replace(' ', "% ")
        )
    } else {
        local_url
    };
    cmd(
        repo,
        &[
            "config",
            "-f",
            ".gitmodules",
            &format!("submodule.{name}.url"),
            &transport,
        ],
    );
    cmd(repo, &["add", "--", ".gitmodules"]);
    cmd(
        repo,
        &[
            "update-index",
            "--add",
            "--cacheinfo",
            &format!("160000,{oid},{path}"),
        ],
    );
}
fn sub_request(action: &str, key: Option<&str>, recursive: bool) -> git::SubmoduleRequest {
    git::SubmoduleRequest {
        action: action.into(),
        key: key.map(str::to_string),
        recursive,
    }
}
#[test]
fn m3_recursive_submodule_workflow() {
    let f = Fixture::new();
    let leaf = test_repo(&f, "leaf source");
    let leaf1 = fixture_commit_file(&leaf, "leaf.sv", "v1\n", "leaf v1");
    let leaf2 = fixture_commit_file(&leaf, "leaf.sv", "v2\n", "leaf v2");
    let mid = test_repo(&f, "mid source");
    fixture_gitlink(&mid, "leaf", "nested/leaf core", &leaf, &leaf1);
    cmd(&mid, &["commit", "-m", "mid v1"]);
    let mid1 = cmd(&mid, &["rev-parse", "HEAD"]);
    fixture_gitlink(&mid, "leaf", "nested/leaf core", &leaf, &leaf2);
    cmd(&mid, &["commit", "-m", "mid v2"]);
    let mid2 = cmd(&mid, &["rev-parse", "HEAD"]);
    let super_repo = test_repo(&f, "super repo");
    fixture_gitlink(&super_repo, "mid", "ip/mid core", &mid, &mid1);
    cmd(&super_repo, &["commit", "-m", "root recorded v1"]);
    let root_head = cmd(&super_repo, &["rev-parse", "HEAD"]);
    // Intentionally stage a different gitlink: update must use INDEX, not parent HEAD.
    fixture_gitlink(&super_repo, "mid", "ip/mid core", &mid, &mid2);
    let mut g = Git::new();
    let root = g.root(&super_repo).unwrap();
    let before = g.submodules(&root).unwrap();
    assert_eq!(before.nodes.len(), 1, "{before:?}");
    let manifest_before = g.manifest(&root).unwrap();
    assert!(!manifest_before.complete && !manifest_before.reproducible);
    assert_eq!(manifest_before.submodules.len(), 1);
    assert!(manifest_before.submodules[0].children_unknown);
    let n = &before.nodes[0];
    assert_eq!(n.head_oid.as_deref(), Some(mid1.as_str()));
    assert_eq!(n.index_oid.as_deref(), Some(mid2.as_str()));
    assert!(!n.initialized && n.children_unknown && n.gitlink_changed && n.actual_oid.is_none());
    assert!(g.submodule_repo_root(&root, "ip/mid core").is_err());
    let init = sub_request("init", Some("ip/mid core"), false);
    let p = g.submodule_plan(&root, &init).unwrap();
    assert!(p.blockers.is_empty(), "{p:?}");
    let r = g.apply_submodules(&root, &init, &p.fingerprint).unwrap();
    assert!(r.success, "{r:?}");
    assert!(!r.tree.as_ref().unwrap().nodes[0].initialized);
    assert!(r.tree.as_ref().unwrap().nodes[0].configured_url.is_some());
    let update = sub_request("update", None, true);
    let p = g.submodule_plan(&root, &update).unwrap();
    assert!(p.blockers.is_empty(), "{p:?}");
    assert_eq!(p.request, update);
    assert!(!p.warnings.is_empty());
    assert!(!p.targets.is_empty());
    let target = &p.targets[0];
    assert_eq!(target.key, "ip/mid core");
    assert_eq!(target.head_oid.as_deref(), Some(mid1.as_str()));
    assert_eq!(target.index_oid.as_deref(), Some(mid2.as_str()));
    assert!(target.declared_url.is_some() && target.configured_url.is_some());
    let _ = (
        target.actual_oid.as_ref(),
        target.initialized,
        target.children_unknown,
        &target.fetch_urls,
    );
    let r = g.apply_submodules(&root, &update, &p.fingerprint).unwrap();
    assert!(r.success, "{r:?}");
    assert_eq!(r.steps.len(), 2, "{r:?}");
    assert!(r
        .steps
        .iter()
        .all(|s| s.action == "update" && !s.message.is_empty()));
    let t = r.tree.unwrap();
    let n = &t.nodes[0];
    assert_eq!(n.actual_oid.as_deref(), Some(mid2.as_str()));
    assert_eq!(n.children[0].actual_oid.as_deref(), Some(leaf2.as_str()));
    assert!(!n.children_unknown && !n.children[0].children_unknown);
    let manifest = g.manifest(&root).unwrap();
    assert!(manifest.complete && !manifest.reproducible && manifest.root_dirty);
    assert_eq!(manifest.submodules.len(), 2);
    assert_eq!(
        manifest.submodules[0].parent_head_oid.as_deref(),
        Some(mid1.as_str())
    );
    assert_eq!(
        manifest.submodules[0].parent_index_oid.as_deref(),
        Some(mid2.as_str())
    );
    assert_eq!(
        manifest.submodules[1].actual_oid.as_deref(),
        Some(leaf2.as_str())
    );
    assert_eq!(manifest.submodules[1].path, "ip/mid core/nested/leaf core");
    assert_eq!(cmd(&root, &["rev-parse", "HEAD"]), root_head); // no parent automatic commit
    let mid_path = root.join("ip/mid core");
    let leaf_path = mid_path.join("nested/leaf core");
    assert_eq!(
        g.submodule_repo_root(&root, "ip/mid core/nested/leaf core")
            .unwrap(),
        leaf_path
    );
    assert!(g.submodule_repo_root(&root, "../leaf source").is_err());
    // Drift alone is repairable, even though parent status reports a modified submodule.
    cmd(&leaf_path, &["switch", "--detach", &leaf1]);
    let drift = g.submodules(&root).unwrap();
    assert_eq!(drift.nodes[0].children[0].version_mismatch, Some(true));
    assert_eq!(drift.nodes[0].local_dirty, Some(false));
    let selected = sub_request("update", Some("ip/mid core/nested/leaf core"), false);
    let p = g.submodule_plan(&root, &selected).unwrap();
    assert!(p.blockers.is_empty(), "{p:?}");
    fs::write(leaf_path.join("dirty.sv"), "untracked\n").unwrap();
    assert!(g
        .apply_submodules(&root, &selected, &p.fingerprint)
        .is_err()); // stale preview
    let blocked = g.submodule_plan(&root, &update).unwrap();
    assert!(
        blocked
            .blockers
            .iter()
            .any(|b| b.contains("nested/leaf core") && b.contains("changes")),
        "{blocked:?}"
    );
    fs::remove_file(leaf_path.join("dirty.sv")).unwrap();
    let p = g.submodule_plan(&root, &selected).unwrap();
    assert!(p.blockers.is_empty(), "{p:?}");
    let r = g
        .apply_submodules(&root, &selected, &p.fingerprint)
        .unwrap();
    assert!(r.success, "{r:?}");
    assert_eq!(cmd(&leaf_path, &["rev-parse", "HEAD"]), leaf2);
    // Explicit sync modifies configuration only.
    cmd(&root, &["config", "submodule.mid.url", "wrong-local-url"]);
    let sync = sub_request("sync", Some("ip/mid core"), false);
    let p = g.submodule_plan(&root, &sync).unwrap();
    assert!(p.blockers.is_empty(), "{p:?}");
    let r = g.apply_submodules(&root, &sync, &p.fingerprint).unwrap();
    assert!(r.success, "{r:?}");
    assert_ne!(
        cmd(&root, &["config", "--get", "submodule.mid.url"]),
        "wrong-local-url"
    );
    // Invalid remote: after a prior node succeeds, report failure, do not claim rollback.
    fixture_gitlink(&root, "bad", "zz missing", &f.dir("not-existing"), &leaf1);
    let p = g.submodule_plan(&root, &update).unwrap();
    assert!(p.blockers.is_empty(), "{p:?}");
    let r = g.apply_submodules(&root, &update, &p.fingerprint).unwrap();
    assert!(!r.success && r.error.is_some(), "{r:?}");
    assert!(r.steps.iter().any(|step| step.ok));
    assert!(r
        .steps
        .iter()
        .any(|step| !step.ok && step.key == "zz missing"));
    assert_eq!(cmd(&root, &["rev-parse", "HEAD"]), root_head);
}
#[test]
fn m3_inconsistent_declarations_and_conflict() {
    use std::io::Write;
    use std::process::Stdio;
    let f = Fixture::new();
    let src = test_repo(&f, "source");
    let one = fixture_commit_file(&src, "a.sv", "one\n", "one");
    let two = fixture_commit_file(&src, "a.sv", "two\n", "two");
    let parent = test_repo(&f, "parent");
    fixture_gitlink(&parent, "child", "child", &src, &one);
    cmd(&parent, &["commit", "-m", "root"]);
    let mut g = Git::new();
    let root = g.root(&parent).unwrap();
    // Remove declaration while retaining index gitlink.
    cmd(
        &root,
        &[
            "config",
            "-f",
            ".gitmodules",
            "--remove-section",
            "submodule.child",
        ],
    );
    cmd(&root, &["add", "--", ".gitmodules"]);
    let t = g.submodules(&root).unwrap();
    assert!(!t.nodes[0].issues.is_empty());
    assert!(!g
        .submodule_plan(&root, &sub_request("update", None, true))
        .unwrap()
        .blockers
        .is_empty());
    fixture_gitlink(&root, "child", "child", &src, &one);
    let mut c = Command::new("git")
        .current_dir(&root)
        .args(["update-index", "--index-info"])
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    let zero = "0".repeat(one.len());
    c.stdin.take().unwrap().write_all(format!("0 {zero}\tchild\n160000 {one} 1\tchild\n160000 {two} 2\tchild\n160000 {one} 3\tchild\n").as_bytes()).unwrap();
    assert!(c.wait().unwrap().success());
    let tree = g.submodules(&root).unwrap();
    assert!(tree.nodes[0].conflict);
    assert!(tree.nodes[0].index_oid.is_none());
    assert!(!g
        .submodule_plan(&root, &sub_request("update", None, true))
        .unwrap()
        .blockers
        .is_empty());
}

#[test]
fn m4_real_diff_modes_and_file_fallbacks() {
    use git::DiffRequest;
    let fixture = Fixture::new();
    let root = test_repo(&fixture, "diff").canonicalize().unwrap();
    let mut g = Git::new();
    let mut req = DiffRequest {
        mode: "staged".into(),
        left: String::new(),
        right: String::new(),
        parent: 0,
        ignore_whitespace: false,
    };
    fs::write(
        root.join("old name.sv"),
        "module a;\n  wire x;\nendmodule\n",
    )
    .unwrap();
    fs::write(root.join("empty.sv"), "").unwrap();
    cmd(&root, &["add", "--", "old name.sv", "empty.sv"]);
    let initial = g.diff_list(&root, &req).unwrap();
    assert_eq!(initial.left, "Empty tree");
    assert_eq!(initial.files.len(), 2);
    let f = initial.files.iter().find(|f| f.path == "empty.sv").unwrap();
    let p = g
        .diff_preview(&root, &req, &initial.left, &initial.right, f)
        .unwrap();
    assert!(p.text.contains("new file mode"));
    cmd(&root, &["commit", "-m", "initial"]);
    let a = cmd(&root, &["rev-parse", "HEAD"]);
    cmd(&root, &["branch", "base-diff"]);
    req.mode = "commit".into();
    req.right = a.clone();
    let first = g.diff_list(&root, &req).unwrap();
    assert_eq!(first.left, "Empty tree");
    let p = g
        .diff_preview(&root, &req, &first.left, &first.right, &first.files[0])
        .unwrap();
    assert!(p.text.contains("new file mode"));

    req.mode = "worktree".into();
    fs::write(
        root.join("old name.sv"),
        "module a;\n  wire y;\nendmodule\n",
    )
    .unwrap();
    fs::write(root.join("new RTL.sv"), "logic [7:0] data;\n").unwrap();
    fs::write(root.join("binary.dat"), [0, 1, 2]).unwrap();
    fs::write(root.join("large.txt"), "x".repeat(600_000)).unwrap();
    let listing = g.diff_list(&root, &req).unwrap();
    let file = listing
        .files
        .iter()
        .find(|f| f.path == "old name.sv")
        .unwrap();
    assert_eq!((file.added, file.deleted), (Some(1), Some(1)));
    let p = g
        .diff_preview(&root, &req, &listing.left, &listing.right, file)
        .unwrap();
    assert!(p.text.contains("-  wire x;") && p.text.contains("+  wire y;"));
    let git_patch = cmd(&root, &["diff", "--", "old name.sv"]);
    assert_eq!(p.text.trim(), git_patch.trim());
    for (path, kind) in [
        ("new RTL.sv", "untracked"),
        ("binary.dat", "summary"),
        ("large.txt", "summary"),
    ] {
        let f = listing.files.iter().find(|f| f.path == path).unwrap();
        let preview = g
            .diff_preview(&root, &req, &listing.left, &listing.right, f)
            .unwrap();
        assert_eq!(preview.kind, kind);
        assert!(!preview.message.is_empty());
    }
    let mut fake = file.clone();
    fake.path = "../outside.txt".into();
    assert!(g
        .diff_preview(&root, &req, &listing.left, &listing.right, &fake)
        .is_err());
    cmd(&root, &["restore", "--", "old name.sv"]);
    cmd(&root, &["mv", "old name.sv", "renamed.sv"]);
    cmd(&root, &["rm", "empty.sv"]);
    cmd(
        &root,
        &["add", "--", "binary.dat", "large.txt", "new RTL.sv"],
    );
    req.mode = "staged".into();
    let staged = g.diff_list(&root, &req).unwrap();
    let rename = staged
        .files
        .iter()
        .find(|f| f.path == "renamed.sv")
        .unwrap();
    assert_eq!(rename.original_path.as_deref(), Some("old name.sv"));
    assert!(g
        .diff_preview(&root, &req, &staged.left, &staged.right, rename)
        .unwrap()
        .text
        .contains("rename from old name.sv"));
    for path in ["binary.dat", "large.txt"] {
        let f = staged.files.iter().find(|f| f.path == path).unwrap();
        assert_eq!(
            g.diff_preview(&root, &req, &staged.left, &staged.right, f)
                .unwrap()
                .kind,
            "summary"
        );
    }
    cmd(&root, &["commit", "-m", "rename and add"]);
    let b = cmd(&root, &["rev-parse", "HEAD"]);
    req.mode = "compare".into();
    req.left = "base-diff".into();
    req.right = b.clone();
    let compare = g.diff_list(&root, &req).unwrap();
    assert_eq!((&compare.left, &compare.right), (&a, &b));
    assert!(compare.files.iter().any(|f| f.status == "D"));
    assert!(compare.files.iter().any(|f| f.status.starts_with('R')));
    cmd(&root, &["branch", "-f", "base-diff", &b]);
    assert!(g
        .diff_preview(
            &root,
            &req,
            &compare.left,
            &compare.right,
            &compare.files[0]
        )
        .is_err());
    assert_eq!(cmd(&root, &["rev-parse", "HEAD"]), b);
    assert!(cmd(&root, &["status", "--porcelain"]).is_empty());
}

#[test]
fn m4_merge_parent_and_whitespace() {
    use git::DiffRequest;
    let fixture = Fixture::new();
    let root = test_repo(&fixture, "merge").canonicalize().unwrap();
    let base = fixture_commit_file(&root, "rtl.sv", "wire x;\n", "base");
    let main = cmd(&root, &["branch", "--show-current"]);
    cmd(&root, &["switch", "-c", "feature-diff"]);
    let second = fixture_commit_file(&root, "second.sv", "wire z;\n", "feature");
    cmd(&root, &["switch", &main]);
    let first = fixture_commit_file(&root, "first.sv", "wire y;\n", "main");
    cmd(&root, &["merge", "--no-ff", "feature-diff", "-m", "merge"]);
    let merge = cmd(&root, &["rev-parse", "HEAD"]);
    let mut g = Git::new();
    let mut req = DiffRequest {
        mode: "commit".into(),
        left: base,
        right: merge.clone(),
        parent: 0,
        ignore_whitespace: false,
    };
    let p1 = g.diff_list(&root, &req).unwrap();
    assert_eq!(p1.parents, vec![first.clone(), second.clone()]);
    assert_eq!(p1.left, first);
    assert_eq!(p1.files[0].path, "second.sv");
    req.parent = 1;
    let p2 = g.diff_list(&root, &req).unwrap();
    assert_eq!(p2.left, second);
    assert_eq!(p2.files[0].path, "first.sv");
    req.parent = 2;
    assert!(g.diff_list(&root, &req).is_err());
    req.mode = "worktree".into();
    req.ignore_whitespace = true;
    fs::write(root.join("rtl.sv"), "wire   x;\n").unwrap();
    let s = g.diff_list(&root, &req).unwrap();
    if let Some(f) = s.files.iter().find(|f| f.path == "rtl.sv") {
        assert!(g
            .diff_preview(&root, &req, &s.left, &s.right, f)
            .unwrap()
            .text
            .is_empty());
    }
    req.ignore_whitespace = false;
    let s = g.diff_list(&root, &req).unwrap();
    assert!(!g
        .diff_preview(&root, &req, &s.left, &s.right, &s.files[0])
        .unwrap()
        .text
        .is_empty());
    assert_eq!(cmd(&root, &["rev-parse", "HEAD"]), merge);
}

#[test]
fn m5_manifest_and_pinned_remote_upgrade() {
    let f = Fixture::new();
    let parent = test_repo(&f, "parent");
    let child_source = test_repo(&f, "source");
    let c1 = fixture_commit_file(&child_source, "rtl.sv", "v1\n", "first");
    let c2 = fixture_commit_file(&child_source, "rtl.sv", "v2\n", "second");
    fixture_gitlink(&parent, "core", "rtl/core", &child_source, &c1);
    cmd(
        &parent,
        &[
            "config",
            "-f",
            ".gitmodules",
            "submodule.core.branch",
            "main",
        ],
    );
    cmd(&parent, &["add", "--", ".gitmodules"]);
    cmd(&parent, &["commit", "-m", "record core"]);
    // Copy only our test-owned repository fixture, then establish the remote
    // tracking ref explicitly. No network or Git-for-Windows shell transport.
    fn copy_fixture(src: &Path, dst: &Path) {
        fs::create_dir_all(dst).unwrap();
        for entry in fs::read_dir(src).unwrap() {
            let entry = entry.unwrap();
            let target = dst.join(entry.file_name());
            if entry.file_type().unwrap().is_dir() {
                copy_fixture(&entry.path(), &target);
            } else {
                fs::copy(entry.path(), target).unwrap();
            }
        }
    }
    let child = parent.join("rtl/core");
    copy_fixture(&child_source, &child);
    cmd(
        &child,
        &["remote", "add", "origin", child_source.to_str().unwrap()],
    );
    cmd(&child, &["update-ref", "refs/remotes/origin/main", &c2]);
    cmd(&child, &["switch", "--detach", &c1]);
    let mut g = Git::new();
    let root = g.root(&parent).unwrap();
    let before = g.manifest(&root).unwrap();
    assert_eq!(before.schema_version, 1);
    assert!(before.captured_at_unix > 0);
    assert!(before.complete && before.reproducible, "{before:?}");
    assert_eq!(before.repository, "parent");
    assert_eq!(
        (
            before.staged_files,
            before.unstaged_files,
            before.untracked_files,
            before.conflicts,
            before.blocker_count,
            before.warning_count
        ),
        (0, 0, 0, 0, 0, 0)
    );
    assert_eq!(before.submodules[0].branch, None);
    assert!(!before.submodules[0].missing);
    assert_eq!(before.submodules[0].local_dirty, Some(false));
    assert_eq!(before.root_branch.as_deref(), Some("main"));
    assert_eq!(
        before.submodules[0].actual_oid.as_deref(),
        Some(c1.as_str())
    );
    let plan = g.remote_upgrade_plan(&root, "rtl/core").unwrap();
    assert_eq!(plan.target_oid, c2);
    assert_eq!(plan.reference, "refs/remotes/origin/main");
    assert_eq!(plan.remote, "origin");
    assert!(!plan.urls.is_empty());
    fs::write(child.join("dirty.sv"), "not committed").unwrap();
    assert!(g
        .apply_remote_upgrade(&root, "rtl/core", &plan.fingerprint)
        .is_err());
    fs::remove_file(child.join("dirty.sv")).unwrap();
    let plan = g.remote_upgrade_plan(&root, "rtl/core").unwrap();
    cmd(&child, &["update-ref", "refs/remotes/origin/main", &c1]);
    assert!(g
        .apply_remote_upgrade(&root, "rtl/core", &plan.fingerprint)
        .is_err());
    cmd(&child, &["update-ref", "refs/remotes/origin/main", &c2]);
    let plan = g.remote_upgrade_plan(&root, "rtl/core").unwrap();
    g.apply_remote_upgrade(&root, "rtl/core", &plan.fingerprint)
        .unwrap();
    let after = g.manifest(&root).unwrap();
    assert_eq!(before.root_oid, after.root_oid);
    assert!(after.root_dirty && !after.reproducible);
    assert_eq!(after.submodules[0].actual_oid.as_deref(), Some(c2.as_str()));
    assert_eq!(
        after.submodules[0].parent_index_oid.as_deref(),
        Some(c1.as_str())
    );
    assert_eq!(after.submodules[0].version_mismatch, Some(true));
    assert_eq!(cmd(&parent, &["diff", "--cached", "--name-only"]), "");
}

#[test]
fn detached_publish_real_remote_and_retry() {
    let f = Fixture::new();
    let local = f.dir("detached local");
    let bare = f.dir("detached remote.git");
    fs::create_dir(&local).unwrap();
    cmd(&local, &["init", "-b", "main"]);
    identity(&local);
    cmd(
        &f.0,
        &["init", "--bare", "-b", "main", bare.to_str().unwrap()],
    );
    let direct = std::env::var_os("GITNEST_FIXTURE_EXT").is_some();
    let url = if direct {
        cmd(&local, &["config", "protocol.ext.allow", "always"]);
        format!(
            "ext::git %s {}",
            bare.to_str()
                .unwrap()
                .replace('\\', "/")
                .replace('%', "%%")
                .replace(' ', "% ")
        )
    } else {
        bare.to_str().unwrap().to_string()
    };
    cmd(&local, &["remote", "add", "origin", &url]);
    fs::write(local.join("rtl.sv"), "old").unwrap();
    fs::write(local.join(".gitignore"), "ignored.tmp\n").unwrap();
    cmd(&local, &["add", "--", "rtl.sv", ".gitignore"]);
    cmd(&local, &["commit", "-m", "initial"]);
    cmd(&local, &["push", "origin", "main:main", "main:other"]);
    cmd(&local, &["fetch", "origin"]);
    let initial = cmd(&local, &["rev-parse", "HEAD"]);
    cmd(&local, &["checkout", "--detach", &initial]);
    let mut g = Git::new();
    let root = g.root(&local).unwrap();
    let targets = g.detached_targets(&root).unwrap();
    assert_eq!(targets.iter().filter(|t| t.direct).count(), 2);
    let target = "refs/remotes/origin/main";
    fs::write(root.join("rtl.sv"), "modified").unwrap();
    fs::write(root.join("new module.sv"), "new").unwrap();
    fs::write(root.join("ignored.tmp"), "ignore").unwrap();
    let plan = g.detached_plan(&root, target).unwrap();
    assert_eq!(plan.changes.len(), 2);
    assert_eq!(plan.outgoing, 0);
    assert_eq!(plan.urls.len(), 1);
    // Remote branch deleted between preview and confirmation: refuse before staging.
    cmd(&bare, &["update-ref", "-d", "refs/heads/main"]);
    assert!(g
        .publish_detached(&root, target, &plan.fingerprint, "change")
        .is_err());
    assert!(g.status(&root).unwrap().changes.iter().all(|c| !c.staged()));
    assert_eq!(cmd(&local, &["rev-parse", "HEAD"]), initial);
    cmd(&bare, &["update-ref", "refs/heads/main", &initial]);
    // Additional untracked file changes the confirmation fingerprint.
    fs::write(root.join("extra.sv"), "extra").unwrap();
    assert!(g
        .publish_detached(&root, target, &plan.fingerprint, "change")
        .is_err());
    fs::remove_file(root.join("extra.sv")).unwrap();
    let plan = g.detached_plan(&root, target).unwrap();
    let result = g
        .publish_detached(&root, target, &plan.fingerprint, "RTL update")
        .unwrap_or_else(|e| panic!("{e}; logs: {:?}", g.logs));
    assert!(
        result.committed && result.pushed && result.verified,
        "{:?}",
        result
    );
    assert_eq!(result.remote, "origin");
    assert_eq!(result.destination, "refs/heads/main");
    assert_eq!(cmd(&bare, &["rev-parse", "main"]), result.oid);
    assert_eq!(cmd(&bare, &["rev-parse", "other"]), initial);
    assert_eq!(cmd(&local, &["rev-parse", "HEAD"]), result.oid);
    assert!(g.status(&root).unwrap().branch.is_none());
    assert!(g.status(&root).unwrap().changes.is_empty());
    assert_eq!(cmd(&bare, &["show", "main:new module.sv"]), "new");
    assert!(!cmd(&bare, &["ls-tree", "--name-only", "main"]).contains("ignored.tmp"));
    // A receive-only hidden ref rejects the push but remains visible to ls-remote.
    // The local detached commit must survive and can be retried without another commit.
    fs::write(root.join("rtl.sv"), "retry").unwrap();
    cmd(&bare, &["config", "receive.hideRefs", "refs/heads/main"]);
    let rejected = g.detached_plan(&root, target).unwrap();
    let result = g
        .publish_detached(&root, target, &rejected.fingerprint, "local only")
        .unwrap();
    assert!(
        result.committed && !result.pushed && !result.verified,
        "{:?}",
        result
    );
    assert!(result.warning.is_some());
    let next = cmd(&root, &["rev-parse", "HEAD"]);
    assert_eq!(next, result.oid);
    assert!(g.status(&root).unwrap().changes.is_empty());
    cmd(&bare, &["config", "--unset", "receive.hideRefs"]);
    let retry = g.detached_plan(&root, target).unwrap();
    assert_eq!(retry.outgoing, 1);
    assert!(retry.changes.is_empty());
    let result = g
        .publish_detached(&root, target, &retry.fingerprint, "")
        .unwrap();
    assert!(!result.committed && result.verified);
    assert_eq!(result.oid, next);
    assert_eq!(cmd(&bare, &["rev-parse", "main"]), next);
    // An older detached checkout may not overwrite the now-advanced branch.
    cmd(&root, &["checkout", "--detach", &initial]);
    fs::write(root.join("rtl.sv"), "older edit").unwrap();
    assert!(g.detached_plan(&root, target).is_err());
    assert!(g.status(&root).unwrap().changes.iter().all(|c| !c.staged()));
}
