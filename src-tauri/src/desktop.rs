use crate::git::{
    BranchListing, CommitInfo, CommitPage, Git, Log, PushTarget, Status, SwitchRequest,
};
use crate::git::{
    DetachedPlan, DetachedResult, DetachedTarget, DiffFile, DiffListing, DiffPreview, DiffRequest,
};
use crate::git::{RemoteUpgradePlan, VersionManifest};
use crate::git::{SubmodulePlan, SubmoduleReport, SubmoduleRequest, SubmoduleTree};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Instant,
};
use tauri::{Manager, State};
use tauri_plugin_dialog::DialogExt;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Repo {
    id: String,
    path: String,
    name: String,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Settings {
    repos: Vec<Repo>,
    selected: Option<String>,
}
struct Store {
    settings: Settings,
    file: PathBuf,
}
type Shared = Arc<Mutex<Store>>;
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Reply<T> {
    ok: bool,
    data: Option<T>,
    message: Option<String>,
    logs: Vec<Log>,
    duration_ms: u64,
}
impl Store {
    fn load(file: PathBuf) -> Result<Self, String> {
        let settings = if file.exists() {
            let bytes = fs::read(&file).map_err(|e| e.to_string())?;
            serde_json::from_slice(&bytes).map_err(|e| {
                format!("Settings file is invalid; preserve it and repair manually: {e}")
            })?
        } else {
            Settings::default()
        };
        Ok(Self { settings, file })
    }
    fn save(&mut self, next: Settings) -> Result<Settings, String> {
        let bytes = serde_json::to_vec_pretty(&next).map_err(|e| e.to_string())?;
        let tmp = self.file.with_extension("json.tmp");
        fs::write(&tmp, bytes).map_err(|e| e.to_string())?;
        fs::rename(&tmp, &self.file).map_err(|e| e.to_string())?;
        self.settings = next;
        Ok(self.settings.clone())
    }
    fn root(&self, id: &str) -> Result<PathBuf, String> {
        let repo = self
            .settings
            .repos
            .iter()
            .find(|r| r.id == id)
            .ok_or("Repository not registered.")?;
        Ok(PathBuf::from(&repo.id))
    }
}
async fn execute<T, F>(shared: Shared, f: F) -> Result<Reply<T>, String>
where
    T: Send + 'static,
    F: FnOnce(&mut Store, &mut Git) -> Result<T, String> + Send + 'static,
{
    let start = Instant::now();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let mut git = Git::new();
        let outcome = match shared.lock() {
            Ok(mut store) => f(&mut store, &mut git),
            Err(_) => Err("Repository state lock failed; restart GitNest.".into()),
        };
        let (data, message) = match outcome {
            Ok(v) => (Some(v), None),
            Err(e) => (None, Some(crate::git::redact(&e))),
        };
        Reply {
            ok: data.is_some(),
            data,
            message,
            logs: git.logs,
            duration_ms: start.elapsed().as_millis() as u64,
        }
    })
    .await;
    // Tauri async commands with borrowed State must return Result. Keep Git
    // operation outcomes inside Reply so the frontend still receives logs.
    Ok(result.unwrap_or_else(|e| Reply {
        ok: false,
        data: None,
        message: Some(format!("Background command failed: {e}")),
        logs: vec![],
        duration_ms: start.elapsed().as_millis() as u64,
    }))
}
#[tauri::command]
async fn list_repos(state: State<'_, Shared>) -> Result<Settings, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        state
            .lock()
            .map(|s| s.settings.clone())
            .map_err(|_| "State lock failed".to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
async fn add_repo(state: State<'_, Shared>, path: String) -> Result<Reply<Settings>, String> {
    execute(state.inner().clone(), move |store, git| {
        let root = git.root(Path::new(&path))?;
        register_repo(store, root)
    })
    .await
}
fn register_repo(store: &mut Store, root: PathBuf) -> Result<Settings, String> {
    let id = root
        .to_str()
        .ok_or("Repository paths must be UTF-8")?
        .to_string();
    let name = root
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(&id)
        .to_string();
    // Windows canonical paths often carry the extended path prefix. Keep it internally.
    let display = id
        .strip_prefix(r"\\?\UNC\")
        .map(|s| format!(r"\\{s}"))
        .or_else(|| id.strip_prefix(r"\\?\").map(str::to_string))
        .unwrap_or_else(|| id.clone());
    let mut next = store.settings.clone();
    if !next.repos.iter().any(|r| r.id == id) {
        next.repos.push(Repo {
            id: id.clone(),
            path: display,
            name,
        });
    }
    next.selected = Some(id);
    store.save(next)
}
#[tauri::command]
async fn select_repo(state: State<'_, Shared>, id: String) -> Result<Reply<Settings>, String> {
    execute(state.inner().clone(), move |store, _| {
        store.root(&id)?;
        let mut next = store.settings.clone();
        next.selected = Some(id);
        store.save(next)
    })
    .await
}
#[tauri::command]
async fn remove_repo(state: State<'_, Shared>, id: String) -> Result<Reply<Settings>, String> {
    execute(state.inner().clone(), move |store, _| {
        store.root(&id)?;
        let mut next = store.settings.clone();
        next.repos.retain(|r| r.id != id);
        if next.selected.as_ref() == Some(&id) {
            next.selected = next.repos.first().map(|r| r.id.clone());
        }
        store.save(next)
    })
    .await
}
#[tauri::command]
async fn repo_status(state: State<'_, Shared>, id: String) -> Result<Reply<Status>, String> {
    execute(state.inner().clone(), move |store, git| {
        git.status(&store.root(&id)?)
    })
    .await
}
#[tauri::command]
async fn change_stage(
    state: State<'_, Shared>,
    id: String,
    paths: Vec<String>,
    unstage: bool,
) -> Result<Reply<()>, String> {
    execute(state.inner().clone(), move |store, git| {
        git.stage(&store.root(&id)?, &paths, unstage)
    })
    .await
}
#[tauri::command]
async fn commit_changes(
    state: State<'_, Shared>,
    id: String,
    message: String,
    branch: String,
    oid: Option<String>,
    index_snapshot: String,
) -> Result<Reply<()>, String> {
    execute(state.inner().clone(), move |store, git| {
        git.commit(
            &store.root(&id)?,
            &message,
            &branch,
            oid.as_deref(),
            &index_snapshot,
        )
    })
    .await
}
#[tauri::command]
async fn detached_targets(
    state: State<'_, Shared>,
    id: String,
) -> Result<Reply<Vec<DetachedTarget>>, String> {
    execute(state.inner().clone(), move |store, git| {
        git.detached_targets(&store.root(&id)?)
    })
    .await
}
#[tauri::command]
async fn preview_detached(
    state: State<'_, Shared>,
    id: String,
    reference: String,
) -> Result<Reply<DetachedPlan>, String> {
    execute(state.inner().clone(), move |store, git| {
        git.detached_plan(&store.root(&id)?, &reference)
    })
    .await
}
#[tauri::command]
async fn publish_detached(
    state: State<'_, Shared>,
    id: String,
    reference: String,
    fingerprint: String,
    message: String,
) -> Result<Reply<DetachedResult>, String> {
    execute(state.inner().clone(), move |store, git| {
        git.publish_detached(&store.root(&id)?, &reference, &fingerprint, &message)
    })
    .await
}
#[tauri::command]
async fn fetch_remote(
    state: State<'_, Shared>,
    id: String,
    remote: String,
) -> Result<Reply<()>, String> {
    execute(state.inner().clone(), move |store, git| {
        git.fetch(&store.root(&id)?, &remote)
    })
    .await
}
#[tauri::command]
async fn pull_ff(
    state: State<'_, Shared>,
    id: String,
    branch: String,
    remote: String,
    destination: String,
    oid: String,
) -> Result<Reply<()>, String> {
    execute(state.inner().clone(), move |store, git| {
        git.pull(&store.root(&id)?, &branch, &remote, &destination, &oid)
    })
    .await
}
#[tauri::command]
async fn preview_push(
    state: State<'_, Shared>,
    id: String,
    remote: String,
) -> Result<Reply<PushTarget>, String> {
    execute(state.inner().clone(), move |store, git| {
        git.push_target(&store.root(&id)?, &remote)
    })
    .await
}
#[tauri::command]
async fn push_commits(
    state: State<'_, Shared>,
    id: String,
    target: PushTarget,
    oid: String,
) -> Result<Reply<()>, String> {
    execute(state.inner().clone(), move |store, git| {
        git.push(&store.root(&id)?, &target, &oid)
    })
    .await
}
#[tauri::command]
async fn list_versions(
    state: State<'_, Shared>,
    id: String,
) -> Result<Reply<BranchListing>, String> {
    execute(state.inner().clone(), move |store, git| {
        git.versions(&store.root(&id)?)
    })
    .await
}
#[tauri::command]
async fn commit_history(
    state: State<'_, Shared>,
    id: String,
    offset: usize,
) -> Result<Reply<CommitPage>, String> {
    execute(state.inner().clone(), move |store, git| {
        git.history(&store.root(&id)?, offset)
    })
    .await
}
#[tauri::command]
async fn find_commit(
    state: State<'_, Shared>,
    id: String,
    input: String,
) -> Result<Reply<CommitInfo>, String> {
    execute(state.inner().clone(), move |store, git| {
        git.resolve_commit(&store.root(&id)?, &input)
    })
    .await
}
#[tauri::command]
async fn switch_version(
    state: State<'_, Shared>,
    id: String,
    request: SwitchRequest,
) -> Result<Reply<()>, String> {
    execute(state.inner().clone(), move |store, git| {
        git.switch_version(&store.root(&id)?, &request)
    })
    .await
}
#[tauri::command]
async fn submodule_tree(
    state: State<'_, Shared>,
    id: String,
) -> Result<Reply<SubmoduleTree>, String> {
    execute(state.inner().clone(), move |store, git| {
        git.submodules(&store.root(&id)?)
    })
    .await
}
#[tauri::command]
async fn preview_submodules(
    state: State<'_, Shared>,
    id: String,
    request: SubmoduleRequest,
) -> Result<Reply<SubmodulePlan>, String> {
    execute(state.inner().clone(), move |store, git| {
        git.submodule_plan(&store.root(&id)?, &request)
    })
    .await
}
#[tauri::command]
async fn run_submodules(
    state: State<'_, Shared>,
    id: String,
    request: SubmoduleRequest,
    fingerprint: String,
) -> Result<Reply<SubmoduleReport>, String> {
    execute(state.inner().clone(), move |store, git| {
        git.apply_submodules(&store.root(&id)?, &request, &fingerprint)
    })
    .await
}
#[tauri::command]
async fn open_submodule_repo(
    state: State<'_, Shared>,
    id: String,
    key: String,
) -> Result<Reply<Settings>, String> {
    execute(state.inner().clone(), move |store, git| {
        let root = git.submodule_repo_root(&store.root(&id)?, &key)?;
        register_repo(store, root)
    })
    .await
}
#[tauri::command]
async fn list_diff(
    state: State<'_, Shared>,
    id: String,
    request: DiffRequest,
) -> Result<Reply<DiffListing>, String> {
    execute(state.inner().clone(), move |store, git| {
        git.diff_list(&store.root(&id)?, &request)
    })
    .await
}
#[tauri::command]
async fn preview_diff(
    state: State<'_, Shared>,
    id: String,
    request: DiffRequest,
    left: String,
    right: String,
    file: DiffFile,
) -> Result<Reply<DiffPreview>, String> {
    execute(state.inner().clone(), move |store, git| {
        git.diff_preview(&store.root(&id)?, &request, &left, &right, &file)
    })
    .await
}
#[tauri::command]
async fn preview_remote_upgrade(
    state: State<'_, Shared>,
    id: String,
    key: String,
) -> Result<Reply<RemoteUpgradePlan>, String> {
    execute(state.inner().clone(), move |store, git| {
        git.remote_upgrade_plan(&store.root(&id)?, &key)
    })
    .await
}
#[tauri::command]
async fn apply_remote_upgrade(
    state: State<'_, Shared>,
    id: String,
    key: String,
    fingerprint: String,
) -> Result<Reply<()>, String> {
    execute(state.inner().clone(), move |store, git| {
        git.apply_remote_upgrade(&store.root(&id)?, &key, &fingerprint)
    })
    .await
}
#[tauri::command]
async fn version_manifest(
    state: State<'_, Shared>,
    id: String,
) -> Result<Reply<VersionManifest>, String> {
    execute(state.inner().clone(), move |store, git| {
        git.manifest(&store.root(&id)?)
    })
    .await
}
#[tauri::command]
async fn save_manifest(
    app: tauri::AppHandle,
    format: String,
    content: String,
) -> Result<Option<String>, String> {
    if content.len() > 4 * 1024 * 1024 {
        return Err("Manifest exceeds 4 MiB".into());
    }
    let extension = match format.as_str() {
        "json" => "json",
        "text" => "txt",
        _ => return Err("Unsupported manifest format".into()),
    };
    tauri::async_runtime::spawn_blocking(move || {
        use std::io::Write;
        let Some(selected) = app
            .dialog()
            .file()
            .set_title("Export GitNest version manifest")
            .set_file_name(format!("gitnest-versions.{extension}"))
            .add_filter("Version manifest", &[extension])
            .blocking_save_file()
        else {
            return Ok(None);
        };
        let path = selected.into_path().map_err(|e| e.to_string())?;
        if path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case(extension))
            != Some(true)
        {
            return Err(format!("Select a .{extension} file"));
        }
        // The destination comes only from the native picker. Do not overwrite existing files.
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .map_err(|e| format!("Unable to create new manifest file: {e}"))?;
        file.write_all(content.as_bytes())
            .map_err(|e| e.to_string())?;
        Ok(Some(path.to_string_lossy().into_owned()))
    })
    .await
    .map_err(|e| e.to_string())?
}
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            fs::create_dir_all(&dir)?;
            let store =
                Store::load(dir.join("repositories.json")).map_err(std::io::Error::other)?;
            app.manage(Arc::new(Mutex::new(store)));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            list_repos,
            add_repo,
            select_repo,
            remove_repo,
            repo_status,
            change_stage,
            commit_changes,
            detached_targets,
            preview_detached,
            publish_detached,
            fetch_remote,
            pull_ff,
            preview_push,
            list_versions,
            commit_history,
            find_commit,
            switch_version,
            submodule_tree,
            preview_submodules,
            run_submodules,
            open_submodule_repo,
            list_diff,
            preview_diff,
            preview_remote_upgrade,
            apply_remote_upgrade,
            version_manifest,
            save_manifest,
            push_commits
        ])
        .run(tauri::generate_context!())
        .expect("GitNest failed to start");
}
