import type {VersionManifest,RemoteUpgradePlan,DetachedTarget,DetachedPlan,DetachedResult} from "../types/git";
import type { DiffRequest, DiffFile, DiffListing, DiffPreview } from "../types/git";
import { invoke } from "@tauri-apps/api/core";
import type { Reply, Settings, Status, PushTarget, BranchListing, CommitPage, CommitInfo, SwitchRequest, SubmoduleTree, SubmoduleRequest, SubmodulePlan, SubmoduleReport } from "../types/git";

export const git = {
  detachedTargets:(id:string)=>invoke<Reply<DetachedTarget[]>>("detached_targets",{id}),
  previewDetached:(id:string,reference:string)=>invoke<Reply<DetachedPlan>>("preview_detached",{id,reference}),
  publishDetached:(id:string,reference:string,fingerprint:string,message:string)=>invoke<Reply<DetachedResult>>("publish_detached",{id,reference,fingerprint,message}),
  previewUpgrade:(id:string,key:string)=>invoke<Reply<RemoteUpgradePlan>>("preview_remote_upgrade",{id,key}),
  applyUpgrade:(id:string,key:string,fingerprint:string)=>invoke<Reply<null>>("apply_remote_upgrade",{id,key,fingerprint}),
  manifest:(id:string)=>invoke<Reply<VersionManifest>>("version_manifest",{id}),
  saveManifest:(format:"json"|"text",content:string)=>invoke<string|null>("save_manifest",{format,content}),
  diffList: (id:string,request:DiffRequest)=>invoke<Reply<DiffListing>>("list_diff",{id,request}),
  diffPreview: (id:string,request:DiffRequest,left:string,right:string,file:DiffFile)=>invoke<Reply<DiffPreview>>("preview_diff",{id,request,left,right,file}),
  openSubmoduleRepo: (id:string,key:string)=>invoke<Reply<Settings>>("open_submodule_repo",{id,key}),
  submodules: (id:string) => invoke<Reply<SubmoduleTree>>("submodule_tree",{id}),
  submodulePlan: (id:string,request:SubmoduleRequest) => invoke<Reply<SubmodulePlan>>("preview_submodules",{id,request}),
  runSubmodules: (id:string,request:SubmoduleRequest,fingerprint:string) => invoke<Reply<SubmoduleReport>>("run_submodules",{id,request,fingerprint}),
  versions: (id: string) => invoke<Reply<BranchListing>>("list_versions", { id }),
  history: (id: string, offset: number) => invoke<Reply<CommitPage>>("commit_history", { id, offset }),
  findCommit: (id: string, input: string) => invoke<Reply<CommitInfo>>("find_commit", { id, input }),
  switchVersion: (id: string, request: SwitchRequest) => invoke<Reply<null>>("switch_version", { id, request }),
  list: () => invoke<Settings>("list_repos"),
  add: (path: string) => invoke<Reply<Settings>>("add_repo", { path }),
  select: (id: string) => invoke<Reply<Settings>>("select_repo", { id }),
  remove: (id: string) => invoke<Reply<Settings>>("remove_repo", { id }),
  status: (id: string) => invoke<Reply<Status>>("repo_status", { id }),
  stage: (id: string, paths: string[], unstage: boolean) => invoke<Reply<null>>("change_stage", { id, paths, unstage }),
  commit: (id: string, message: string, status: Status) => invoke<Reply<null>>("commit_changes", { id, message, branch: status.branch, oid: status.oid, indexSnapshot: status.indexSnapshot }),
  fetch: (id: string, remote: string) => invoke<Reply<null>>("fetch_remote", { id, remote }),
  pull: (id: string, status: Status) => invoke<Reply<null>>("pull_ff", { id, branch: status.branch, oid: status.oid, remote: status.upstreamRemote, destination: status.upstreamRef }),
  pushTarget: (id: string, remote: string) => invoke<Reply<PushTarget>>("preview_push", { id, remote }),
  push: (id: string, target: PushTarget, oid: string) => invoke<Reply<null>>("push_commits", { id, target, oid }),
};

