use super::{parse_status, redact, utf8, Git, Status};
use std::{
    collections::{BTreeMap, HashSet},
    fs,
    hash::{Hash, Hasher},
    path::{Component, Path, PathBuf},
};

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
#[cfg_attr(
    feature = "desktop",
    derive(serde::Serialize),
    serde(rename_all = "camelCase")
)]
pub struct SubmoduleNode {
    pub key: String,
    pub path: String,
    pub disk_path: String,
    pub declared_name: Option<String>,
    pub declared_url: Option<String>,
    pub configured_url: Option<String>,
    pub fetch_urls: Vec<String>,
    pub head_oid: Option<String>,
    pub index_oid: Option<String>,
    pub actual_oid: Option<String>,
    pub branch: Option<String>,
    pub initialized: bool,
    pub missing: bool,
    pub dirty: Option<bool>,
    pub local_dirty: Option<bool>,
    pub gitlink_changed: bool,
    pub version_mismatch: Option<bool>,
    pub conflict: bool,
    pub children_unknown: bool,
    pub issues: Vec<String>,
    pub descendant_issues: usize,
    pub children: Vec<SubmoduleNode>,
}
#[derive(Clone, Debug, Hash)]
#[cfg_attr(
    feature = "desktop",
    derive(serde::Serialize),
    serde(rename_all = "camelCase")
)]
pub struct SubmoduleTree {
    pub root_oid: Option<String>,
    pub root_index_snapshot: String,
    pub blockers: Vec<String>,
    pub warnings: Vec<String>,
    pub nodes: Vec<SubmoduleNode>,
}
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "desktop",
    derive(serde::Serialize, serde::Deserialize),
    serde(rename_all = "camelCase")
)]
pub struct SubmoduleRequest {
    pub action: String,
    pub key: Option<String>,
    pub recursive: bool,
}
#[derive(Clone, Debug)]
#[cfg_attr(
    feature = "desktop",
    derive(serde::Serialize),
    serde(rename_all = "camelCase")
)]
pub struct SubmoduleTarget {
    pub key: String,
    pub head_oid: Option<String>,
    pub index_oid: Option<String>,
    pub actual_oid: Option<String>,
    pub declared_url: Option<String>,
    pub configured_url: Option<String>,
    pub fetch_urls: Vec<String>,
    pub initialized: bool,
    pub children_unknown: bool,
}
#[derive(Clone, Debug)]
#[cfg_attr(
    feature = "desktop",
    derive(serde::Serialize),
    serde(rename_all = "camelCase")
)]
pub struct SubmodulePlan {
    pub request: SubmoduleRequest,
    pub fingerprint: String,
    pub targets: Vec<SubmoduleTarget>,
    pub blockers: Vec<String>,
    pub warnings: Vec<String>,
}
#[derive(Clone, Debug)]
#[cfg_attr(
    feature = "desktop",
    derive(serde::Serialize),
    serde(rename_all = "camelCase")
)]
pub struct SubmoduleStep {
    pub key: String,
    pub action: String,
    pub ok: bool,
    pub message: String,
}
#[derive(Clone, Debug)]
#[cfg_attr(
    feature = "desktop",
    derive(serde::Serialize),
    serde(rename_all = "camelCase")
)]
pub struct SubmoduleReport {
    pub success: bool,
    pub steps: Vec<SubmoduleStep>,
    pub error: Option<String>,
    pub tree: Option<SubmoduleTree>,
}
#[derive(Default)]
struct Declaration {
    paths: Vec<String>,
    urls: Vec<String>,
}
#[derive(Default)]
struct Link {
    head: Option<String>,
    index: Option<String>,
    conflict: bool,
    declarations: Vec<(String, Option<String>)>,
    issues: Vec<String>,
}
const MAX_DEPTH: usize = 24;
const MAX_NODES: usize = 2048;

fn safe_path(value: &str) -> bool {
    if value.is_empty()
        || value.contains('\\')
        || value.contains(':')
        || value.starts_with('/')
        || value
            .split('/')
            .any(|c| c.is_empty() || c == "." || c == ".." || c.eq_ignore_ascii_case(".git"))
    {
        return false;
    }
    Path::new(value)
        .components()
        .all(|c| matches!(c, Component::Normal(_)))
}
fn validate_path_prefix(root: &Path, path: &str) -> Result<(), String> {
    if !safe_path(path) {
        return Err("Unsafe submodule path; refusing traversal.".into());
    }
    let mut prefix = root.to_path_buf();
    for component in path.split('/') {
        prefix.push(component);
        match fs::symlink_metadata(&prefix) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Ok(meta) if meta.is_dir() && !meta.file_type().is_symlink() => {
                if prefix.canonicalize().map_err(|e| e.to_string())? != prefix {
                    return Err("Submodule path prefix resolves to an unexpected location.".into());
                }
            }
            Ok(_) => return Err("Submodule path prefix is not a normal directory.".into()),
            Err(e) => return Err(format!("Cannot inspect submodule path prefix: {e}")),
        }
    }
    Ok(())
}
fn display_path(path: &Path) -> String {
    let p = path.to_string_lossy();
    p.strip_prefix(r"\\?\UNC\")
        .map(|s| format!(r"\\{s}"))
        .or_else(|| p.strip_prefix(r"\\?\").map(str::to_string))
        .unwrap_or_else(|| p.into_owned())
}
fn join_key(prefix: &str, path: &str) -> String {
    if prefix.is_empty() {
        path.into()
    } else {
        format!("{prefix}/{path}")
    }
}
fn find_node<'a>(nodes: &'a [SubmoduleNode], key: &str) -> Option<&'a SubmoduleNode> {
    nodes.iter().find_map(|n| {
        if n.key == key {
            Some(n)
        } else {
            find_node(&n.children, key)
        }
    })
}
fn scope<'a>(tree: &'a SubmoduleTree, key: Option<&str>) -> Result<Vec<&'a SubmoduleNode>, String> {
    if let Some(key) = key {
        Ok(vec![
            find_node(&tree.nodes, key).ok_or("Submodule no longer exists; refresh.")?
        ])
    } else {
        Ok(tree.nodes.iter().collect())
    }
}
fn issue_count(n: &SubmoduleNode) -> usize {
    (if !n.initialized
        || n.version_mismatch == Some(true)
        || n.dirty == Some(true)
        || n.conflict
        || n.gitlink_changed
        || !n.issues.is_empty()
    {
        1
    } else {
        0
    }) + n.descendant_issues
}
fn own_dirty(status: &Status) -> bool {
    // A child HEAD moving relative to its recorded gitlink is repairable, not
    // an edit to the parent. Check all initialized children independently.
    status.changes.iter().any(|c| {
        !(c.submodule && c.index == '.' && c.worktree == 'M' && !c.conflict && !c.untracked)
    })
}
fn parent_blockers(status: &Status) -> Vec<String> {
    let mut out = vec![];
    if status.changes.iter().any(|c| c.conflict) {
        out.push("Parent index contains unresolved conflicts.".into());
    }
    if status.changes.iter().any(|c| {
        (c.path == ".gitmodules" || c.original_path.as_deref() == Some(".gitmodules"))
            && (c.worktree != '.' || c.untracked || c.conflict)
    }) {
        out.push("Working-tree .gitmodules differs from index; stage or restore it explicitly before submodule operations.".into());
    }
    out
}
fn collect_targets(n: &SubmoduleNode, recursive: bool, out: &mut Vec<SubmoduleTarget>) {
    out.push(SubmoduleTarget {
        key: n.key.clone(),
        head_oid: n.head_oid.clone(),
        index_oid: n.index_oid.clone(),
        actual_oid: n.actual_oid.clone(),
        declared_url: n.declared_url.clone(),
        configured_url: n.configured_url.clone(),
        fetch_urls: n.fetch_urls.clone(),
        initialized: n.initialized,
        children_unknown: n.children_unknown,
    });
    if recursive {
        for child in &n.children {
            collect_targets(child, true, out);
        }
    }
}
fn node_blockers(n: &SubmoduleNode, recursive: bool, action: &str, out: &mut Vec<String>) {
    for issue in &n.issues {
        out.push(format!("{}: {issue}", n.key));
    }
    if n.conflict {
        out.push(format!("{}: conflicting gitlink", n.key));
    }
    if n.index_oid.is_none() {
        out.push(format!("{}: no stage-0 gitlink in parent index", n.key));
    }
    if action == "update" && n.local_dirty == Some(true) {
        out.push(format!(
            "{}: staged, unstaged, untracked or conflicting changes in submodule",
            n.key
        ));
    }
    // Even a non-recursive checkout can change nested gitlink declarations.
    // Conservatively scan related initialized descendants before checkout.
    if recursive || action == "update" {
        for child in &n.children {
            node_blockers(child, true, action, out);
        }
    }
}

impl Git {
    // Avoid letting a broken/deinitialized descendant make its entire parent
    // status unreadable. Gitlink state and descendant dirtiness are derived
    // separately from index/HEAD plus each validated child repository.
    fn submodule_scan_status(&mut self, root: &Path) -> Result<Status, String> {
        self.validate(root)?;
        let data = self.checked(
            root,
            &[
                "status",
                "--porcelain=v2",
                "--branch",
                "-z",
                "--untracked-files=all",
                "--ignore-submodules=all",
            ],
            false,
        )?;
        let mut status = parse_status(&data)?;
        let index = self.checked(root, &["ls-files", "--stage", "-z"], false)?;
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        index.hash(&mut hasher);
        status.index_snapshot = format!("{:016x}", hasher.finish());
        Ok(status)
    }
    fn submodule_fetch_urls(&mut self, root: &Path) -> Result<Vec<String>, String> {
        let remotes = self.checked(root, &["remote"], false)?;
        let mut urls = vec![];
        for remote in utf8(&remotes)?.lines() {
            if remote.starts_with('-') {
                return Err("Invalid configured remote name.".into());
            }
            let bytes = self.checked(root, &["remote", "get-url", "--all", remote], false)?;
            for url in utf8(&bytes)?.lines() {
                urls.push(format!("{remote}: {}", redact(url)));
            }
        }
        Ok(urls)
    }
    fn submodule_declarations(
        &mut self,
        root: &Path,
    ) -> Result<BTreeMap<String, Declaration>, String> {
        let file = root.join(".gitmodules");
        match fs::symlink_metadata(&file) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(BTreeMap::new()),
            Ok(meta) if meta.is_file() && !meta.file_type().is_symlink() => {}
            _ => return Err(".gitmodules is not a regular file.".into()),
        }
        let old = self.logs.len();
        let result = self.raw(
            root,
            &[
                "config",
                "--no-includes",
                "--file",
                ".gitmodules",
                "--null",
                "--get-regexp",
                r"^submodule\..*\.(path|url)$",
            ],
            false,
        )?;
        if result.status.code() == Some(1) {
            self.logs.truncate(old);
            return Ok(BTreeMap::new());
        }
        if !result.status.success() {
            return Err("Cannot parse .gitmodules.".into());
        }
        let mut result_map: BTreeMap<String, Declaration> = BTreeMap::new();
        for entry in utf8(&result.stdout)?.split('\0').filter(|v| !v.is_empty()) {
            let (key, value) = entry
                .split_once('\n')
                .ok_or("Malformed .gitmodules output.")?;
            let (name, field) = key
                .strip_prefix("submodule.")
                .and_then(|k| k.rsplit_once('.'))
                .ok_or("Malformed submodule declaration.")?;
            let d = result_map.entry(name.to_string()).or_default();
            match field {
                "path" => d.paths.push(value.into()),
                "url" => d.urls.push(value.into()),
                _ => {}
            }
        }
        Ok(result_map)
    }
    fn scan_links(
        &mut self,
        root: &Path,
        status: &Status,
    ) -> Result<(BTreeMap<String, Link>, Vec<String>), String> {
        let mut links: BTreeMap<String, Link> = BTreeMap::new();
        let mut warnings = vec![];
        if let Some(oid) = &status.oid {
            let data = self.checked(root, &["ls-tree", "-r", "-z", oid], false)?;
            for entry in utf8(&data)?.split('\0').filter(|v| !v.is_empty()) {
                let (meta, path) = entry.split_once('\t').ok_or("Malformed HEAD tree.")?;
                let fields: Vec<_> = meta.split_whitespace().collect();
                if fields.len() != 3 {
                    return Err("Malformed HEAD tree fields.".into());
                }
                if fields[0] == "160000" {
                    links.entry(path.into()).or_default().head = Some(fields[2].into());
                }
            }
        }
        let data = self.checked(root, &["ls-files", "--stage", "-z"], false)?;
        let mut conflicts = HashSet::new();
        let mut tracked_modules = false;
        for entry in utf8(&data)?.split('\0').filter(|v| !v.is_empty()) {
            let (meta, path) = entry.split_once('\t').ok_or("Malformed index entry.")?;
            let fields: Vec<_> = meta.split_whitespace().collect();
            if fields.len() != 3 {
                return Err("Malformed index fields.".into());
            }
            if path == ".gitmodules" && fields[2] == "0" && matches!(fields[0], "100644" | "100755")
            {
                tracked_modules = true;
            }
            if fields[2] != "0" {
                conflicts.insert(path.to_string());
            }
            if fields[0] == "160000" {
                let link = links.entry(path.into()).or_default();
                if fields[2] == "0" {
                    link.index = Some(fields[1].into());
                }
            }
        }
        if root.join(".gitmodules").exists() && !tracked_modules {
            warnings.push(".gitmodules is not a stage-0 tracked regular file.".into());
        }
        match self.submodule_declarations(root) {
            Ok(declarations) => {
                for (name, d) in declarations {
                    if d.paths.is_empty() {
                        warnings.push(format!("Submodule {name:?} has no path declaration."));
                    }
                    for path in &d.paths {
                        let link = links.entry(path.clone()).or_default();
                        if !safe_path(&name) {
                            link.issues.push("Unsafe .gitmodules section name.".into());
                        }
                        let url = (d.urls.len() == 1 && !d.urls[0].is_empty())
                            .then(|| redact(&d.urls[0]));
                        if d.paths.len() != 1 || url.is_none() {
                            link.issues
                                .push("Duplicate path/URL or missing declared URL.".into());
                        }
                        link.declarations.push((name.clone(), url));
                    }
                }
            }
            Err(e) => warnings.push(e),
        }
        for (path, link) in &mut links {
            link.conflict = conflicts.contains(path);
            if link.declarations.len() != 1 {
                link.issues
                    .push("No unique .gitmodules declaration for this gitlink.".into());
            }
            if link.index.is_none() {
                link.issues
                    .push("No stage-0 index gitlink (may be a staged removal).".into());
            }
        }
        Ok((links, warnings))
    }
    fn scan_nodes(
        &mut self,
        root: &Path,
        prefix: &str,
        status: &Status,
        depth: usize,
        budget: &mut usize,
        only: Option<&str>,
    ) -> Result<(Vec<SubmoduleNode>, Vec<String>), String> {
        if depth > MAX_DEPTH {
            return Err("Submodule tree depth limit exceeded.".into());
        }
        let (links, warnings) = self.scan_links(root, status)?;
        let mut nodes = vec![];
        for (path, link) in links {
            if only.is_some_and(|wanted| wanted != path) {
                continue;
            }
            if *budget == 0 {
                return Err("Submodule tree exceeds safety node limit.".into());
            }
            *budget -= 1;
            let expected = root.join(&path);
            let (name, url) = link
                .declarations
                .first()
                .cloned()
                .map(|(n, u)| (Some(n), u))
                .unwrap_or((None, None));
            let configured_url = if let Some(name) = &name {
                self.config(root, &format!("submodule.{name}.url"))?
                    .map(|u| redact(&u))
            } else {
                None
            };
            let mut node = SubmoduleNode {
                key: join_key(prefix, &path),
                path: path.clone(),
                disk_path: display_path(&expected),
                declared_name: name,
                declared_url: url,
                configured_url,
                fetch_urls: vec![],
                head_oid: link.head.clone(),
                index_oid: link.index.clone(),
                actual_oid: None,
                branch: None,
                initialized: false,
                missing: false,
                dirty: None,
                local_dirty: None,
                gitlink_changed: link.head != link.index,
                version_mismatch: None,
                conflict: link.conflict,
                children_unknown: true,
                issues: link.issues,
                descendant_issues: 0,
                children: vec![],
            };
            if let Err(e) = validate_path_prefix(root, &path) {
                node.issues.push(e);
                nodes.push(node);
                continue;
            }
            match fs::symlink_metadata(&expected) {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    node.missing = true;
                }
                Ok(meta) if meta.is_dir() && !meta.file_type().is_symlink() => {
                    match expected.canonicalize() {
                        Ok(canonical) if canonical == expected && canonical.starts_with(root) => {
                            if canonical.join(".git").exists() {
                                match self.submodule_scan_status(&canonical) {
                                    Ok(s) => {
                                        node.initialized = true;
                                        node.actual_oid = s.oid.clone();
                                        node.branch = s.branch.clone();
                                        node.dirty = Some(!s.changes.is_empty());
                                        node.local_dirty = Some(own_dirty(&s));
                                        match self.submodule_fetch_urls(&canonical) {
                                            Ok(urls) => node.fetch_urls = urls,
                                            Err(e) => node.issues.push(e),
                                        }
                                        node.version_mismatch = s
                                            .oid
                                            .as_ref()
                                            .zip(node.index_oid.as_ref())
                                            .map(|(a, b)| a != b);
                                        if s.oid.is_none() {
                                            node.issues.push(
                                                "Initialized repository has no HEAD commit.".into(),
                                            );
                                        }
                                        if let Err(e) = self.ensure_normal(&canonical) {
                                            node.issues.push(e);
                                        }
                                        node.issues.extend(parent_blockers(&s));
                                        match self.scan_nodes(
                                            &canonical,
                                            &node.key,
                                            &s,
                                            depth + 1,
                                            budget,
                                            None,
                                        ) {
                                            Ok((children, child_warnings)) => {
                                                node.children = children;
                                                let staged_links = node
                                                    .children
                                                    .iter()
                                                    .any(|c| c.gitlink_changed || c.conflict);
                                                let local = own_dirty(&s) || staged_links;
                                                node.local_dirty = Some(local);
                                                node.dirty = Some(
                                                    local
                                                        || node.children.iter().any(|c| {
                                                            c.version_mismatch == Some(true)
                                                                || c.dirty == Some(true)
                                                        }),
                                                );
                                                node.children_unknown = false;
                                                node.issues.extend(child_warnings);
                                            }
                                            Err(e) => node.issues.push(e),
                                        }
                                    }
                                    Err(e) => node
                                        .issues
                                        .push(format!("Cannot read submodule repository: {e}")),
                                }
                            } else {
                                match fs::read_dir(&canonical) {
                                    Ok(mut d) => {
                                        if d.next().is_some() {
                                            node.issues.push(
                                                "Uninitialized directory is not empty.".into(),
                                            );
                                        }
                                    }
                                    Err(e) => {
                                        node.issues.push(format!("Cannot read directory: {e}"))
                                    }
                                }
                            }
                        }
                        _ => node
                            .issues
                            .push("Submodule path resolves to an unexpected location.".into()),
                    }
                }
                Ok(_) => node
                    .issues
                    .push("Submodule path is not a normal directory.".into()),
                Err(e) => node
                    .issues
                    .push(format!("Cannot inspect submodule path: {e}")),
            }
            node.descendant_issues = node.children.iter().map(issue_count).sum();
            nodes.push(node);
        }
        Ok((nodes, warnings))
    }
    pub fn submodules(&mut self, root: &Path) -> Result<SubmoduleTree, String> {
        let status = self.submodule_scan_status(root)?;
        let mut blockers = parent_blockers(&status);
        if let Err(e) = self.ensure_normal(root) {
            blockers.push(e);
        }
        let (nodes, warnings) =
            self.scan_nodes(root, "", &status, 0, &mut MAX_NODES.clone(), None)?;
        blockers.extend(warnings.iter().cloned());
        if nodes.iter().any(|n| n.conflict) {
            blockers.push("Parent index contains a conflicting gitlink.".into());
        }
        Ok(SubmoduleTree {
            root_oid: status.oid,
            root_index_snapshot: status.index_snapshot,
            blockers,
            warnings,
            nodes,
        })
    }
    pub fn submodule_repo_root(&mut self, root: &Path, key: &str) -> Result<PathBuf, String> {
        validate_path_prefix(root, key)?;
        let tree = self.submodules(root)?;
        let node = find_node(&tree.nodes, key).ok_or("Submodule no longer exists; refresh.")?;
        if !node.initialized {
            return Err("Initialize the submodule first.".into());
        }
        let expected = root.join(key);
        if expected.canonicalize().map_err(|e| e.to_string())? != expected {
            return Err("Submodule path changed.".into());
        }
        self.validate(&expected)?;
        Ok(expected)
    }
    pub fn submodule_plan(
        &mut self,
        root: &Path,
        request: &SubmoduleRequest,
    ) -> Result<SubmodulePlan, String> {
        let tree = self.submodules(root)?;
        Self::plan_from_tree(&tree, request)
    }
    fn plan_from_tree(
        tree: &SubmoduleTree,
        request: &SubmoduleRequest,
    ) -> Result<SubmodulePlan, String> {
        if !matches!(request.action.as_str(), "init" | "sync" | "update") {
            return Err("Unsupported submodule operation.".into());
        }
        let nodes = scope(tree, request.key.as_deref())?;
        let mut blockers = tree.blockers.clone();
        let mut warnings = vec![];
        let mut targets = vec![];
        for n in nodes {
            collect_targets(n, request.recursive, &mut targets);
            node_blockers(n, request.recursive, &request.action, &mut blockers);
        }
        if targets.is_empty() {
            blockers.push("No submodules in selected scope.".into());
        }
        if request.action == "update" {
            warnings.push("Checkout uses parent INDEX gitlinks, not remote branch tips. Git may clone or fetch missing objects. No auto sync, force, stash, reset or commit.".into());
            if request.recursive {
                warnings.push("After parent checkout or initialization, previously unknown or changed nested targets/URLs may appear. GitNest rescans before continuing; operations are not atomic.".into());
            }
        } else if request.action == "init" {
            warnings.push("Init registers the URL/config only; it does not clone or checkout. Use update to recorded commit to initialize working trees.".into());
        } else {
            warnings.push("Sync updates registered URL configuration from .gitmodules, not commits. Unregistered modules may be skipped by Git.".into());
        }
        let mut h = std::collections::hash_map::DefaultHasher::new();
        tree.hash(&mut h);
        request.hash(&mut h);
        Ok(SubmodulePlan {
            request: request.clone(),
            fingerprint: format!("{:016x}", h.finish()),
            targets,
            blockers,
            warnings,
        })
    }
    fn submodule_cli(&mut self, parent: &Path, action: &str, path: &str) -> Result<(), String> {
        // Production always uses the public Git command, preserving configured
        // protocol policy. The private helper and protocol overrides are confined
        // to the explicitly created test fixtures.
        #[cfg(not(test))]
        let mut args = vec!["submodule"];
        #[cfg(test)]
        let mut args = if std::env::var_os("GITNEST_FIXTURE_EXT").is_some() {
            vec![
                "-c",
                "protocol.file.allow=always",
                "-c",
                "protocol.ext.allow=always",
                "-c",
                "core.longpaths=true",
                "submodule--helper",
            ]
        } else {
            vec![
                "-c",
                "protocol.file.allow=always",
                "-c",
                "core.longpaths=true",
                "submodule",
            ]
        };
        args.push(action);
        if action == "update" {
            args.extend(["--init", "--checkout"]);
        }
        args.extend(["--", path]);
        self.checked(parent, &args, true)?;
        Ok(())
    }
    fn parent_nodes(
        &mut self,
        parent: &Path,
        prefix: &str,
        path: &str,
    ) -> Result<Vec<SubmoduleNode>, String> {
        let status = self.submodule_scan_status(parent)?;
        let blockers = parent_blockers(&status);
        if !blockers.is_empty() {
            return Err(blockers.join("; "));
        }
        self.ensure_normal(parent)?;
        let (nodes, warnings) = self.scan_nodes(
            parent,
            prefix,
            &status,
            0,
            &mut MAX_NODES.clone(),
            Some(path),
        )?;
        if !warnings.is_empty() {
            return Err(warnings.join("; "));
        }
        Ok(nodes)
    }
    fn run_submodule_node(
        &mut self,
        parent: &Path,
        prefix: &str,
        expected: &SubmoduleNode,
        request: &SubmoduleRequest,
        steps: &mut Vec<SubmoduleStep>,
        budget: &mut usize,
    ) -> Result<(), String> {
        if *budget == 0 {
            return Err("Operation node limit exceeded.".into());
        }
        *budget -= 1;
        let key = expected.key.clone();
        let result = (|| {
            let fresh = self
                .parent_nodes(parent, prefix, &expected.path)?
                .into_iter()
                .find(|n| n.key == key)
                .ok_or("Submodule disappeared before operation.")?;
            if fresh.index_oid != expected.index_oid
                || fresh.declared_url != expected.declared_url
                || fresh.configured_url != expected.configured_url
                || fresh.actual_oid != expected.actual_oid
                || fresh.fetch_urls != expected.fetch_urls
            {
                return Err(
                    "Submodule target/configuration/HEAD changed; refresh and preview again."
                        .into(),
                );
            }
            let mut blockers = vec![];
            node_blockers(&fresh, request.recursive, &request.action, &mut blockers);
            if !blockers.is_empty() {
                return Err(blockers.join("; "));
            }
            self.submodule_cli(parent, &request.action, &fresh.path)?;
            let after = self
                .parent_nodes(parent, prefix, &expected.path)?
                .into_iter()
                .find(|n| n.key == key)
                .ok_or("Submodule disappeared after operation.")?;
            if request.action == "update"
                && (!after.initialized
                    || after.actual_oid != fresh.index_oid
                    || after.index_oid != fresh.index_oid)
            {
                return Err(
                    "Update completed but actual HEAD does not match the confirmed index gitlink."
                        .into(),
                );
            }
            if request.action == "init" && after.configured_url.is_none() {
                return Err("Init completed but no URL configuration was found.".into());
            }
            Ok(after)
        })();
        let after = match result {
            Ok(after) => {
                steps.push(SubmoduleStep {
                    key: key.clone(),
                    action: request.action.clone(),
                    ok: true,
                    message: if request.action == "update" {
                        format!(
                            "Verified HEAD {}",
                            after.actual_oid.as_deref().unwrap_or("unknown")
                        )
                    } else {
                        "Git command completed".into()
                    },
                });
                after
            }
            Err(error) => {
                steps.push(SubmoduleStep {
                    key: key.clone(),
                    action: request.action.clone(),
                    ok: false,
                    message: redact(&error),
                });
                return Err(format!("{key}: {error}"));
            }
        };
        if request.recursive && after.initialized {
            let child_root = parent.join(&after.path);
            if after.children_unknown || !after.issues.is_empty() {
                return Err(format!(
                    "{key}: cannot safely enumerate nested submodules after operation."
                ));
            }
            // The post-checkout index decides the next level. Do not assume
            // pre-checkout children or URLs still apply.
            for child in &after.children {
                self.run_submodule_node(&child_root, &key, child, request, steps, budget)?;
            }
        }
        Ok(())
    }
    pub fn apply_submodules(
        &mut self,
        root: &Path,
        request: &SubmoduleRequest,
        fingerprint: &str,
    ) -> Result<SubmoduleReport, String> {
        let tree = self.submodules(root)?;
        let plan = Self::plan_from_tree(&tree, request)?;
        if plan.fingerprint != fingerprint {
            return Err("Submodule state changed; refresh and confirm a new preview.".into());
        }
        if !plan.blockers.is_empty() {
            return Err(plan.blockers.join("; "));
        }
        let chosen = scope(&tree, request.key.as_deref())?;
        let mut steps = vec![];
        let mut error = None;
        let mut budget = MAX_NODES;
        for n in chosen {
            let prefix = n
                .key
                .strip_suffix(&n.path)
                .unwrap_or("")
                .trim_end_matches('/');
            let parent = if prefix.is_empty() {
                root.to_path_buf()
            } else {
                root.join(prefix)
            };
            // Revalidate registered root-relative parent path on disk.
            if self.validate(&parent).is_err() {
                error = Some(format!("{}: parent repository changed.", n.key));
                break;
            }
            if let Err(e) =
                self.run_submodule_node(&parent, prefix, n, request, &mut steps, &mut budget)
            {
                error = Some(redact(&e));
                break;
            }
        }
        let final_tree = match self.submodules(root) {
            Ok(tree) => Some(tree),
            Err(e) => {
                if error.is_none() {
                    error = Some(format!("Final verification failed: {e}"));
                }
                None
            }
        };
        if request.action == "update" && error.is_none() {
            if let Some(t) = &final_tree {
                let mut stack = match scope(t, request.key.as_deref()) {
                    Ok(nodes) => nodes,
                    Err(e) => {
                        error = Some(e);
                        vec![]
                    }
                };
                while let Some(n) = stack.pop() {
                    if !n.initialized
                        || n.version_mismatch != Some(false)
                        || n.local_dirty != Some(false)
                        || !n.issues.is_empty()
                    {
                        error = Some(format!(
                            "Final verification: {} is not at a clean recorded version.",
                            n.key
                        ));
                        break;
                    }
                    if request.recursive {
                        if n.children_unknown {
                            error = Some(format!("Final verification: {} subtree unknown.", n.key));
                            break;
                        }
                        stack.extend(n.children.iter());
                    }
                }
            }
        }
        Ok(SubmoduleReport {
            success: error.is_none(),
            steps,
            error,
            tree: final_tree,
        })
    }
}

#[derive(Clone, Debug, Hash)]
#[cfg_attr(
    feature = "desktop",
    derive(serde::Serialize),
    serde(rename_all = "camelCase")
)]
pub struct RemoteUpgradePlan {
    pub key: String,
    pub remote: String,
    pub reference: String,
    pub target_oid: String,
    pub current_oid: String,
    pub current_branch: Option<String>,
    pub urls: Vec<String>,
    pub fingerprint: String,
}
impl Git {
    // Explicitly upgrade one initialized submodule to the locally fetched remote
    // tracking tip. Fetch is deliberately a separate, existing user action.
    pub fn remote_upgrade_plan(
        &mut self,
        root: &Path,
        key: &str,
    ) -> Result<RemoteUpgradePlan, String> {
        let tree = self.submodules(root)?;
        if !tree.blockers.is_empty() {
            return Err(tree.blockers.join("; "));
        }
        let n = find_node(&tree.nodes, key).ok_or("Submodule not found")?;
        let mut blockers = Vec::new();
        node_blockers(n, true, "update", &mut blockers);
        if !blockers.is_empty() {
            return Err(blockers.join("; "));
        }
        let child = self.submodule_repo_root(root, key)?;
        let status = self.status(&child)?;
        self.ensure_normal(&child)?;
        if !status.changes.is_empty() {
            return Err("Remote upgrade requires a clean submodule including descendants.".into());
        }
        let current_oid = status.oid.clone().ok_or("Submodule has no HEAD")?;
        if n.actual_oid.as_deref() != Some(&current_oid) {
            return Err("Submodule changed during preview".into());
        }
        let name = n
            .declared_name
            .as_ref()
            .ok_or("Missing submodule declaration")?;
        let parent = child
            .ancestors()
            .nth(n.path.split('/').count())
            .ok_or("Missing parent")?;
        self.validate(parent)?;
        let branch_config = format!("submodule.{name}.branch");
        let configured = self.config(parent, &branch_config)?;
        let mut branch = if configured.is_some() {
            configured
        } else {
            let result = self.raw(
                parent,
                &["config", "--blob", ":.gitmodules", "--get", &branch_config],
                false,
            )?;
            if result.status.success() {
                Some(
                    utf8(&result.stdout)?
                        .trim_end_matches(['\r', '\n'])
                        .to_string(),
                )
            } else if result.status.code() == Some(1) {
                None
            } else {
                return Err("Cannot read submodule branch from index".into());
            }
        };
        if branch.as_deref() == Some(".") {
            branch = Some(
                self.status(parent)?
                    .branch
                    .ok_or("Parent is detached; branch=. cannot resolve")?,
            );
        }
        let remote = if let Some(b) = &status.branch {
            self.config(&child, &format!("branch.{b}.remote"))?
                .unwrap_or_else(|| "origin".into())
        } else {
            "origin".into()
        };
        Self::remote(&status, &remote)?;
        let reference = match branch {
            Some(b) if !b.is_empty() => format!("refs/remotes/{remote}/{b}"),
            Some(_) => return Err("Configured remote branch is empty".into()),
            None => {
                let sym = format!("refs/remotes/{remote}/HEAD");
                utf8(&self.checked(&child, &["symbolic-ref", "--quiet", &sym], false)?)?
                    .trim()
                    .to_string()
            }
        };
        if !reference.starts_with(&format!("refs/remotes/{remote}/"))
            || reference.ends_with("/HEAD")
        {
            return Err("Remote branch cannot be resolved".into());
        }
        let target = self.resolve_commit(&child, &reference)?.oid;
        let urls = utf8(&self.checked(&child, &["remote", "get-url", "--all", &remote], false)?)?
            .lines()
            .map(redact)
            .collect();
        let mut plan = RemoteUpgradePlan {
            key: key.into(),
            remote,
            reference,
            target_oid: target,
            current_oid,
            current_branch: status.branch,
            urls,
            fingerprint: String::new(),
        };
        let mut h = std::collections::hash_map::DefaultHasher::new();
        tree.hash(&mut h);
        plan.hash(&mut h);
        plan.fingerprint = format!("{:016x}", h.finish());
        Ok(plan)
    }
    pub fn apply_remote_upgrade(
        &mut self,
        root: &Path,
        key: &str,
        fingerprint: &str,
    ) -> Result<(), String> {
        let plan = self.remote_upgrade_plan(root, key)?;
        if plan.fingerprint != fingerprint {
            return Err("Remote upgrade target or repository state changed; preview again.".into());
        }
        let child = self.submodule_repo_root(root, key)?;
        self.switch_version(
            &child,
            &super::SwitchRequest {
                mode: "detach".into(),
                reference: None,
                oid: plan.target_oid,
                name: None,
                current_branch: plan.current_branch,
                current_oid: Some(plan.current_oid),
            },
        )?;
        Ok(())
    }
}
