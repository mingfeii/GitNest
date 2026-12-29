export interface Repo { id: string; path: string; name: string }
export interface Settings { repos: Repo[]; selected: string | null }
export interface Change { path: string; originalPath: string | null; index: string; worktree: string; conflict: boolean; untracked: boolean; submodule: boolean }
export interface Status { branch: string | null; oid: string | null; upstream: string | null; ahead: number | null; behind: number | null; changes: Change[]; remotes: string[]; upstreamRemote: string | null; upstreamRef: string | null; indexSnapshot: string }
export interface DetachedTarget {reference:string;remote:string;destination:string;oid:string;direct:boolean}
export interface DetachedPlan {target:DetachedTarget;head:string;urls:string[];changes:Change[];outgoing:number;fingerprint:string}
export interface DetachedResult {oid:string;remote:string;destination:string;committed:boolean;pushed:boolean;verified:boolean;warning:string|null}
export interface PushTarget { branch: string; remote: string; destination: string; urls: string[]; setUpstream: boolean }
export interface GitLog { command: string; exitCode: number | null; durationMs: number; output: string }
export interface Reply<T> { ok: boolean; data: T | null; message: string | null; logs: GitLog[]; durationMs: number }
export const staged = (c: Change) => !c.conflict && !c.untracked && c.index !== ".";
export const unstaged = (c: Change) => !c.conflict && (c.untracked || c.worktree !== ".");

export interface BranchInfo { reference: string; name: string; oid: string; remote: boolean; current: boolean; upstream: string | null; tracking: string | null; pointsAtHead: boolean; containsHead: boolean; reflogSource: boolean; suggestedLocal: string | null }
export interface BranchListing { branches: BranchInfo[]; reflogEvidence: string | null }
export interface CommitInfo { oid: string; parents: string[]; author: string; date: string; subject: string; decorations: string }
export interface CommitPage { commits: CommitInfo[]; nextOffset: number | null }
export type SwitchMode = "local" | "tracking" | "detach" | "create";
export interface SwitchRequest { mode: SwitchMode; reference: string | null; oid: string; name: string | null; currentBranch: string | null; currentOid: string | null }

export function fuzzyMatch(name: string, query: string) {
  const q = query.toLowerCase().trim(), n = name.toLowerCase();
  let pos = 0;
  for (const c of q) { pos = n.indexOf(c, pos); if (pos === -1) return false; pos++; }
  return true;
}

export interface SubmoduleNode {
  key:string; path:string; diskPath:string; declaredName:string|null; declaredUrl:string|null; configuredUrl:string|null; fetchUrls:string[];
  headOid:string|null; indexOid:string|null; actualOid:string|null; branch:string|null; initialized:boolean; missing:boolean;
  dirty:boolean|null; localDirty:boolean|null; gitlinkChanged:boolean; versionMismatch:boolean|null; conflict:boolean;
  childrenUnknown:boolean; issues:string[]; descendantIssues:number; children:SubmoduleNode[];
}
export interface SubmoduleTree { rootOid:string|null; rootIndexSnapshot:string; blockers:string[]; warnings:string[]; nodes:SubmoduleNode[] }
export type SubmoduleAction = "init"|"sync"|"update";
export interface SubmoduleRequest { action:SubmoduleAction; key:string|null; recursive:boolean }
export interface SubmoduleTarget { key:string; headOid:string|null; indexOid:string|null; actualOid:string|null; declaredUrl:string|null; configuredUrl:string|null; fetchUrls:string[]; initialized:boolean; childrenUnknown:boolean }
export interface SubmodulePlan { request:SubmoduleRequest; fingerprint:string; targets:SubmoduleTarget[]; blockers:string[]; warnings:string[] }
export interface SubmoduleStep { key:string; action:string; ok:boolean; message:string }
export interface SubmoduleReport { success:boolean; steps:SubmoduleStep[]; error:string|null; tree:SubmoduleTree|null }
export function flattenSubmodules(nodes:SubmoduleNode[]):SubmoduleNode[] {
  return nodes.flatMap(node=>[node,...flattenSubmodules(node.children)]);
}
export type DiffMode = "worktree" | "staged" | "compare" | "commit";
export interface DiffRequest { mode:DiffMode; left:string; right:string; parent:number; ignoreWhitespace:boolean }
export interface DiffFile { path:string; originalPath:string|null; status:string; added:number|null; deleted:number|null; binary:boolean }
export interface DiffListing { left:string; right:string; parents:string[]; files:DiffFile[] }
export interface DiffPreview { kind:"patch"|"untracked"|"summary"; text:string; message:string }
export const defaultDiff = ():DiffRequest => ({mode:"worktree",left:"",right:"",parent:0,ignoreWhitespace:false});

export interface ComparisonEndpoint { label:string; revision:string }
export interface ComparisonPlan { base:ComparisonEndpoint; targets:ComparisonEndpoint[] }
export const branchEndpoint = (branch:BranchInfo):ComparisonEndpoint => ({label:branch.name,revision:branch.reference});
export const headEndpoint = (oid:string):ComparisonEndpoint => ({label:"Detached HEAD · "+oid.slice(0,12),revision:oid});
export function branchComparison(branches:BranchInfo[],selection:string[]):ComparisonPlan|null {
  const byRef=new Map(branches.map(b=>[b.reference,b]));
  const endpoints=[...new Set(selection)].flatMap(ref=>{const branch=byRef.get(ref);return branch?[branchEndpoint(branch)]:[];});
  return endpoints.length>=2?{base:endpoints[0],targets:endpoints.slice(1)}:null;
}
export function comparisonRequest(plan:ComparisonPlan,index:number,ignoreWhitespace=false):DiffRequest {
  return {...defaultDiff(),mode:"compare",left:plan.base.revision,right:plan.targets[index].revision,ignoreWhitespace};
}

export interface ManifestNode {path:string;parentHeadOid:string|null;parentIndexOid:string|null;actualOid:string|null;branch:string|null;initialized:boolean;missing:boolean;dirty:boolean|null;localDirty:boolean|null;versionMismatch:boolean|null;conflict:boolean;childrenUnknown:boolean;issueCount:number}
export interface VersionManifest {schemaVersion:number;capturedAtUnix:number;repository:string;rootOid:string|null;rootBranch:string|null;rootDirty:boolean;stagedFiles:number;unstagedFiles:number;untrackedFiles:number;conflicts:number;complete:boolean;reproducible:boolean;blockerCount:number;warningCount:number;submodules:ManifestNode[]}

export interface RemoteUpgradePlan {key:string;remote:string;reference:string;targetOid:string;currentOid:string;currentBranch:string|null;urls:string[];fingerprint:string}
