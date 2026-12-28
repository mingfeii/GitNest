use super::{submodules::SubmoduleNode, Git};
use std::{
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

#[derive(Clone, Debug)]
#[cfg_attr(
    feature = "desktop",
    derive(serde::Serialize),
    serde(rename_all = "camelCase")
)]
pub struct ManifestNode {
    pub path: String,
    pub parent_head_oid: Option<String>,
    pub parent_index_oid: Option<String>,
    pub actual_oid: Option<String>,
    pub branch: Option<String>,
    pub initialized: bool,
    pub missing: bool,
    pub dirty: Option<bool>,
    pub local_dirty: Option<bool>,
    pub version_mismatch: Option<bool>,
    pub conflict: bool,
    pub children_unknown: bool,
    pub issue_count: usize,
}
#[derive(Clone, Debug)]
#[cfg_attr(
    feature = "desktop",
    derive(serde::Serialize),
    serde(rename_all = "camelCase")
)]
pub struct VersionManifest {
    pub schema_version: u32,
    pub captured_at_unix: u64,
    pub repository: String,
    pub root_oid: Option<String>,
    pub root_branch: Option<String>,
    pub root_dirty: bool,
    pub staged_files: usize,
    pub unstaged_files: usize,
    pub untracked_files: usize,
    pub conflicts: usize,
    pub complete: bool,
    pub reproducible: bool,
    pub blocker_count: usize,
    pub warning_count: usize,
    pub submodules: Vec<ManifestNode>,
}
fn collect(nodes: &[SubmoduleNode], out: &mut Vec<ManifestNode>) {
    for n in nodes {
        out.push(ManifestNode {
            path: n.key.clone(),
            parent_head_oid: n.head_oid.clone(),
            parent_index_oid: n.index_oid.clone(),
            actual_oid: n.actual_oid.clone(),
            branch: n.branch.clone(),
            initialized: n.initialized,
            missing: n.missing,
            dirty: n.dirty,
            local_dirty: n.local_dirty,
            version_mismatch: n.version_mismatch,
            conflict: n.conflict,
            children_unknown: n.children_unknown,
            issue_count: n.issues.len(),
        });
        collect(&n.children, out);
    }
}
impl Git {
    pub fn manifest(&mut self, root: &Path) -> Result<VersionManifest, String> {
        let before = self.status(root)?;
        let tree = self.submodules(root)?;
        let after = self.status(root)?;
        if before.oid != after.oid
            || before.branch != after.branch
            || before.index_snapshot != after.index_snapshot
            || before.changes != after.changes
            || tree.root_oid != after.oid
            || tree.root_index_snapshot != after.index_snapshot
        {
            return Err(
                "Repository state changed during scan; refresh and generate the manifest again."
                    .into(),
            );
        }
        let mut submodules = Vec::new();
        collect(&tree.nodes, &mut submodules);
        let complete = tree.blockers.is_empty()
            && tree.warnings.is_empty()
            && submodules.iter().all(|n| {
                n.initialized
                    && !n.children_unknown
                    && n.actual_oid.is_some()
                    && n.dirty.is_some()
                    && n.issue_count == 0
                    && !n.conflict
            });
        let root_dirty = !after.changes.is_empty();
        let reproducible = complete
            && !root_dirty
            && after.oid.is_some()
            && tree.blockers.is_empty()
            && submodules.iter().all(|n| {
                n.dirty == Some(false)
                    && n.parent_head_oid == n.parent_index_oid
                    && n.parent_index_oid == n.actual_oid
            });
        Ok(VersionManifest {
            schema_version: 1,
            captured_at_unix: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_err(|e| e.to_string())?
                .as_secs(),
            repository: root
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("repository")
                .into(),
            root_oid: after.oid,
            root_branch: after.branch,
            root_dirty,
            staged_files: after.changes.iter().filter(|c| c.staged()).count(),
            unstaged_files: after
                .changes
                .iter()
                .filter(|c| c.unstaged() && !c.untracked)
                .count(),
            untracked_files: after.changes.iter().filter(|c| c.untracked).count(),
            conflicts: after.changes.iter().filter(|c| c.conflict).count(),
            complete,
            reproducible,
            blocker_count: tree.blockers.len(),
            warning_count: tree.warnings.len(),
            submodules,
        })
    }
}
