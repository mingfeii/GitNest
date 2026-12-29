import { ManifestView } from "./Manifest";
import {FileFilter} from "./FileFilter";
import {FileList,FileViewToggle,useFileViewMode} from "./FileList";
import type {FileViewMode} from "./FileList";
import {fileMatches} from "./experience";
import type {FileScope} from "./experience";
import type {VersionManifest,DetachedTarget} from "./types/git";
import {WorkspaceCache,nearestRegisteredParent,normalizedRepoPath,isRepoAncestor} from "./workspaceCache";
import {emptyRepoSession} from "./repoSession";
import type {RepoSession,WorkspaceTab} from "./repoSession";
import { DiffView, DiffDetails } from "./DiffView";
import {defaultDiff,comparisonRequest} from "./types/git";
import type {DiffRequest,DiffListing,DiffFile,DiffPreview,ComparisonPlan} from "./types/git";
import { useEffect, useMemo, useRef, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { git } from "./api/git";
import { SubmodulesView, SubmoduleDetails, actionName } from "./Submodules";
import { BranchesView, HistoryView, VersionDetails } from "./Versions";
import { staged, unstaged, flattenSubmodules } from "./types/git";
import type { Change, GitLog, Reply, Settings, Status, BranchInfo, BranchListing, CommitInfo, SwitchMode, SwitchRequest, SubmoduleTree, SubmoduleRequest, SubmodulePlan, SubmoduleReport } from "./types/git";

type Pending = { title: string; details: string; action: () => Promise<void>; label: string };
type LogEntry = GitLog & { repo: string; time: string };
const short = (oid: string | null) => oid?.slice(0, 12) ?? "尚无提交";
const statusLabel = (c: Change, index: boolean) => c.conflict ? "U" : c.untracked ? "?" : index ? c.index : c.worktree;
const emptySettings: Settings = { repos: [], selected: null };

function FileGroup({ title, rows, index, selected, setSelected, disabled, action, onDiff, mode, searching }: {
  title: string; rows: Change[]; index: boolean; selected: string[]; setSelected: (v: string[]) => void; disabled: boolean; action?: (paths: string[]) => void; onDiff?: (c:Change)=>void; mode:FileViewMode; searching:boolean;
}) {
  const selectedSet=useMemo(()=>new Set(selected),[selected]);
  const all = rows.length > 0 && rows.every(c => selectedSet.has(c.path));
  const togglePaths=(paths:string[],checked:boolean)=>{const next=new Set(selected);paths.forEach(p=>checked?next.add(p):next.delete(p));setSelected([...next]);};
  const toggle = (path: string) => togglePaths([path],!selectedSet.has(path));
  const selection = rows.filter(c => selectedSet.has(c.path)).map(c => c.path);
  return <section className="file-group">
    <div className="group-heading">
      {action && <input aria-label={title + " 全选"} type="checkbox" checked={all} disabled={disabled || !rows.length} onChange={() => togglePaths(rows.map(c=>c.path),!all)}/>}
      <h3>{title} <span className="count">{rows.length}</span></h3>
      {action && <button className="small" disabled={disabled || !selection.length} onClick={() => action(selection)}>{index ? "取消暂存" : "暂存"}{selection.length > 0 && " (" + selection.length + ")"}</button>}
    </div>
    {rows.length === 0 ? <div className="empty-row">无文件</div> : <FileList entries={rows} mode={mode} searching={searching} selected={action?selectedSet:undefined} onToggleFolder={action?togglePaths:undefined} disabled={disabled} renderFile={(c,name)=><div className="file-row">
      {action && <input type="checkbox" aria-label={c.path} checked={selectedSet.has(c.path)} onChange={() => toggle(c.path)} disabled={disabled}/>}
      <span className={"file-code code-" + statusLabel(c,index)}>{statusLabel(c,index)}</span>
      <span className="file-path" title={c.originalPath ? c.originalPath + " → " + c.path : c.path}>{c.originalPath && <span className="old-path">{c.originalPath} → </span>}{name}{c.submodule && <span className="muted"> [submodule]</span>}</span>
      {onDiff && <button className="small" disabled={disabled} onClick={()=>onDiff(c)}>Diff</button>}
      {action && <button className="row-action" title={index ? "取消暂存此文件" : "暂存此文件"} disabled={disabled} onClick={() => action([c.path])}>{index ? "−" : "+"}</button>}
    </div>}/>}
  </section>;
}

export function App() {
  const [fileView,setFileView]=useFileViewMode();
  const loadedPages=useRef(new Set<string>());
  const workspaceCache=useRef(new WorkspaceCache<RepoSession>());
  const [cachedView,setCachedView]=useState(false);
  const [settings, setSettings] = useState<Settings>(emptySettings);
  const [status, setStatus] = useState<Status | null>(null);
  const [remote, setRemote] = useState("");
  const [busy, setBusy] = useState("");
  const [lastRefresh,setLastRefresh]=useState<string|null>(null);
  const busyRef = useRef(false);
  const [notice, setNotice] = useState<{ kind: "success" | "error" | "info"; text: string }>({kind:"info",text:"选择本地 Git 仓库开始。"});
  const [logs, setLogs] = useState<LogEntry[]>([]);
  const [logsOpen, setLogsOpen] = useState(false);
  const [message, setMessage] = useState("");
  const [detachedTargets,setDetachedTargets]=useState<DetachedTarget[]|null>(null);
  const [detachedRef,setDetachedRef]=useState("");
  const [lastPublished,setLastPublished]=useState<RepoSession["lastPublished"]>(null);
  const [returnedFrom,setReturnedFrom]=useState<string|null>(null);
  const [selectedStaged, setSelectedStaged] = useState<string[]>([]);
  const [selectedWork, setSelectedWork] = useState<string[]>([]);
  const [selectedUntracked, setSelectedUntracked] = useState<string[]>([]);
  const [tab, setTab] = useState<WorkspaceTab>("changes");
  const [branchListing,setBranchListing]=useState<BranchListing|null>(null);
  const [branchPreview,setBranchPreview]=useState<BranchInfo|null>(null);
  const [branchSelection,setBranchSelection]=useState<string[]>([]);
  const [comparison,setComparison]=useState<ComparisonPlan|null>(null);
  const [commits,setCommits]=useState<CommitInfo[]>([]);
  const [nextOffset,setNextOffset]=useState<number|null>(null);
  const [commitPreview,setCommitPreview]=useState<CommitInfo|null>(null);
  const [subTree,setSubTree]=useState<SubmoduleTree|null>(null);
  const [selectedSub,setSelectedSub]=useState<string|null>(null);
  const [subPlan,setSubPlan]=useState<SubmodulePlan|null>(null);
  const [subReport,setSubReport]=useState<SubmoduleReport|null>(null);
  const [diffRequest,setDiffRequest]=useState<DiffRequest>(defaultDiff);
  const [diffListing,setDiffListing]=useState<DiffListing|null>(null);
  const [diffFile,setDiffFile]=useState<DiffFile|null>(null);
  const [diffPreview,setDiffPreview]=useState<DiffPreview|null>(null);
  const [manifest,setManifest]=useState<VersionManifest|null>(null);
  const [fileQuery,setFileQuery]=useState("");
  const [fileScope,setFileScope]=useState<FileScope>("all");
  const [customSuffix,setCustomSuffix]=useState("");
  const [repoQuery,setRepoQuery]=useState("");
  const [layout,setLayout]=useState<"standard"|"compact"|"focus">(()=>{try{const x=localStorage.getItem("gitnest-layout");return x==="compact"||x==="focus"?x:"standard";}catch{return "standard";}});
  useEffect(()=>{try{localStorage.setItem("gitnest-layout",layout);}catch{}},[layout]);
  const [pending, setPending] = useState<Pending | null>(null);
  const repo = settings.repos.find(r => r.id === settings.selected);
  const id = repo?.id;
  const parentRepo=repo?nearestRegisteredParent(settings.repos,repo):undefined;
  const locked = !!busy || !!pending;
  const {stagedRows,workRows,newRows,conflictRows}=useMemo(()=>({
    stagedRows:status?.changes.filter(staged)??[],workRows:status?.changes.filter(c=>unstaged(c)&&!c.untracked)??[],newRows:status?.changes.filter(c=>c.untracked)??[],conflictRows:status?.changes.filter(c=>c.conflict)??[]
  }),[status?.changes]);
  const {visibleStaged,visibleWork,visibleNew,visibleConflicts}=useMemo(()=>{
    const matches=(c:Change)=>fileMatches(c.path,c.originalPath,fileQuery,fileScope,customSuffix);
    return {visibleStaged:stagedRows.filter(matches),visibleWork:workRows.filter(matches),visibleNew:newRows.filter(matches),visibleConflicts:conflictRows.filter(matches)};
  },[stagedRows,workRows,newRows,conflictRows,fileQuery,fileScope,customSuffix]);
  const searching=!!fileQuery.trim()||fileScope!=="all";
  const hiddenStaged=stagedRows.length-visibleStaged.length;
  function filterFiles(q:string,scope:FileScope,custom:string){setFileQuery(q);setFileScope(scope);setCustomSuffix(custom);clearSelection();}
  async function loadManifest(target:string){
    loadedPages.current.delete("manifest");setManifest(null);const m=report(await git.manifest(target),target);
    if(!m)throw new Error("未返回版本清单");setManifest(m);loadedPages.current.add("manifest");
  }
  function report<T>(reply: Reply<T>, target: string) {
    const time = new Date().toLocaleTimeString();
    if (reply.logs.length) setLogs(old => [...reply.logs.map(l => ({...l,repo:target,time})).reverse(), ...old].slice(0, 250));
    if (!reply.ok) throw new Error(reply.message || "Git 操作失败");
    return reply.data;
  }
  function captureSession():RepoSession{
    return {tab,status,remote,lastRefresh,message,detachedTargets,detachedRef,lastPublished,selectedStaged,selectedWork,selectedUntracked,branchListing,branchPreview,branchSelection,comparison,commits,nextOffset,commitPreview,subTree,selectedSub,diffRequest,diffListing,diffFile,diffPreview,manifest,fileQuery,fileScope,customSuffix,loadedPages:[...loadedPages.current]};
  }
  function restoreSession(s:RepoSession,page:WorkspaceTab=s.tab){
    loadedPages.current=new Set(s.loadedPages);setTab(page);setStatus(s.status);setRemote(s.remote);setLastRefresh(s.lastRefresh);setMessage(s.message);
    setDetachedTargets(s.detachedTargets);setDetachedRef(s.detachedRef);setLastPublished(s.lastPublished);setSelectedStaged(s.selectedStaged);setSelectedWork(s.selectedWork);setSelectedUntracked(s.selectedUntracked);
    setBranchListing(s.branchListing);setBranchPreview(s.branchPreview);setBranchSelection(s.branchSelection);setComparison(s.comparison);setCommits(s.commits);setNextOffset(s.nextOffset);setCommitPreview(s.commitPreview);
    setSubTree(s.subTree);setSelectedSub(s.selectedSub);setSubPlan(null);setSubReport(null);setDiffRequest(s.diffRequest);setDiffListing(s.diffListing);setDiffFile(s.diffFile);setDiffPreview(s.diffPreview);setManifest(s.manifest);
    setFileQuery(s.fileQuery);setFileScope(s.fileScope);setCustomSuffix(s.customSuffix);
  }
  function invalidateRelated(){if(repo)workspaceCache.current.invalidateRelated(repo.path,repo.id);}
  function clearSelection() { setSelectedStaged([]); setSelectedWork([]); setSelectedUntracked([]); }
  function clearVersions() {setBranchListing(null);setBranchPreview(null);setCommits([]);setNextOffset(null);setCommitPreview(null);setSubTree(null);setSelectedSub(null);setSubPlan(null);setSubReport(null);}
  function clearDiff(){loadedPages.current.delete("diff");setDiffListing(null);setDiffFile(null);setDiffPreview(null);}
  function changeDiff(request:DiffRequest){
    setDiffRequest(request);clearDiff();
    if(id&&!locked&&request.mode==="commit"&&diffRequest.mode==="commit"&&request.right===diffRequest.right&&request.parent!==diffRequest.parent){
      void run("比较父提交",()=>loadDiff(id,request));
    }
  }
  async function loadDiff(target:string,request:DiffRequest,path?:string){
    clearDiff();
    const data=report(await git.diffList(target,request),target);
    if(!data)throw new Error("未返回差异列表");
    setDiffListing(data);loadedPages.current.add("diff");
    if(path){const f=data.files.find(x=>x.path===path);if(f){setDiffFile(f);setDiffPreview(report(await git.diffPreview(target,request,data.left,data.right,f),target));}}
  }
  function openDiff(request:DiffRequest,path?:string){
    if(!id||locked)return;
    setComparison(null);
    setTab("diff");setDiffRequest(request);clearDiff();
    void run("读取差异",()=>loadDiff(id,request,path));
  }
  function openComparison(plan:ComparisonPlan){
    if(!id||locked||!plan.targets.length)return;
    const request=comparisonRequest(plan,0);
    setComparison(plan);setTab("diff");setDiffRequest(request);clearDiff();
    void run("读取差异",()=>loadDiff(id,request));
  }
  function selectComparison(index:number){
    if(!id||locked||!comparison?.targets[index])return;
    const request=comparisonRequest(comparison,index,diffRequest.ignoreWhitespace);
    setDiffRequest(request);clearDiff();
    void run("读取差异",()=>loadDiff(id,request));
  }
  function selectDiff(file:DiffFile){
    if(!id||!diffListing||!diffListing.left||!diffListing.right)return;
    const listing=diffListing;
    setDiffFile(file);setDiffPreview(null);
    void run("读取文件差异",async()=>{setDiffPreview(report(await git.diffPreview(id,diffRequest,listing.left,listing.right,file),id));});
  }
  async function loadBranches(target:string) {
    const data=report(await git.versions(target),target);
    if(!data)throw new Error("未返回分支列表");
    setBranchListing(data);loadedPages.current.add("branches");
    setBranchPreview(old=>old?data.branches.find(b=>b.reference===old.reference)??null:null);
    setBranchSelection(old=>old.filter(ref=>data.branches.some(b=>b.reference===ref)));
  }
  async function loadHistory(target:string, offset=0) {
    const data=report(await git.history(target,offset),target);
    if(!data)throw new Error("未返回提交历史");
    setCommits(old=>offset ? [...old,...data.commits.filter(c=>!old.some(o=>o.oid===c.oid))] : data.commits);
    setNextOffset(data.nextOffset);loadedPages.current.add("history");
    if(!offset)setCommitPreview(old=>old?data.commits.find(c=>c.oid===old.oid)??null:null);
  }
  async function loadSubmodules(target:string) {
    const data=report(await git.submodules(target),target);
    if(!data)throw new Error("未返回 Submodule 状态树");
    setSubTree(data);loadedPages.current.add("submodules");
    setSelectedSub(old=>old&&flattenSubmodules(data.nodes).some(n=>n.key===old)?old:null);
  }
  async function loadPage(target:string,page:WorkspaceTab,request:DiffRequest,path?:string){
    if(page==="branches")await loadBranches(target);
    if(page==="history")await loadHistory(target);
    if(page==="submodules")await loadSubmodules(target);
    if(page==="manifest")await loadManifest(target);
    if(page==="diff"&&(!["compare","commit"].includes(request.mode)||request.right.trim())&&(request.mode!=="compare"||request.left.trim()))await loadDiff(target,request,path);
  }
  async function refresh(target: string, page:WorkspaceTab=tab, session:RepoSession=captureSession()) {
    // Keep the cached screen visible during the status read; controls remain locked.
    loadedPages.current.clear();setSubPlan(null);setSubReport(null);setDetachedTargets(null);setDetachedRef("");
    try {
      const data = report(await git.status(target), target);
      if (!data) throw new Error("Git 未返回状态");
      setStatus(data);setLastRefresh(new Date().toLocaleTimeString());setCachedView(false);
      setRemote(data.remotes.includes(session.remote)?session.remote:data.upstreamRemote&&data.remotes.includes(data.upstreamRemote)?data.upstreamRemote:data.remotes[0]??"");
      clearSelection();
    } catch(e) {
      setStatus(null);setLastRefresh(null);setCachedView(false);setRemote("");clearSelection();clearVersions();clearDiff();setManifest(null);
      if(page==="submodules")await loadSubmodules(target);throw e;
    }
    // All previously read pages are invalid after a Git mutation/manual refresh.
    // Refresh the visible page only; the rest load lazily.
    if(page!=="branches"){setBranchListing(null);setBranchPreview(null);}
    if(page!=="history"){setCommits([]);setNextOffset(null);setCommitPreview(null);}
    if(page!=="submodules")setSubTree(null);
    if(page!=="diff")clearDiff();
    if(page!=="manifest")setManifest(null);
    try{await loadPage(target,page,session.diffRequest,session.diffFile?.path);}
    catch(e){
      if(page==="branches"){setBranchListing(null);setBranchPreview(null);}
      if(page==="history"){setCommits([]);setNextOffset(null);setCommitPreview(null);}
      if(page==="submodules")setSubTree(null);
      if(page==="diff")clearDiff();
      if(page==="manifest")setManifest(null);
      throw e;
    }
  }
  async function run(label: string, fn: () => Promise<void>) {
    if (busyRef.current) return;
    busyRef.current = true; setBusy(label);
    try { await fn(); }
    catch(e) { setNotice({kind:"error",text:e instanceof Error ? e.message : String(e)}); setLogsOpen(true); }
    finally { busyRef.current=false; setBusy(""); }
  }
  async function applySettings(data: Settings | null, page?:WorkspaceTab) {
    if (!data) throw new Error("未返回仓库列表");
    const cache=workspaceCache.current;
    if(repo&&data.repos.some(r=>r.id===repo.id))cache.save(repo.id,repo.path,captureSession(),!status);
    cache.prune(data.repos.map(r=>r.id));setSettings(data);setReturnedFrom(null);
    if(data.selected===id&&id){
      if(page&&page!==tab){setTab(page);if(!loadedPages.current.has(page))await loadPage(id,page,diffRequest);}
      return;
    }
    const target=data.selected;
    const entry=target?cache.get(target):undefined;
    const session=entry?.session??emptyRepoSession();
    const next=page??session.tab;
    restoreSession(session,next);setCachedView(!!entry?.session.status);
    if(!target)return;
    if(!entry||entry.stale||!session.status){await refresh(target,next,session);return;}
    if(!loadedPages.current.has(next))await loadPage(target,next,session.diffRequest,session.diffFile?.path);
  }
  function selectWorkspace(target:string,page?:WorkspaceTab,childPath?:string){
    if(locked||target===id)return;
    const cached=workspaceCache.current.get(target);
    void run(cached&&!cached.stale?"切换仓库":"切换并更新仓库",async()=>{
      await applySettings(report(await git.select(target),target),page);
      if(childPath){setReturnedFrom(childPath);setFileQuery("");setFileScope("all");setCustomSuffix("");clearSelection();}
      setNotice({kind:"success",text:cached&&!cached.stale&&cached.session.status?"已切换仓库 · 复用已读取数据":"已切换仓库"});
    });
  }
  useEffect(() => { void run("读取配置", async () => { await applySettings(await git.list()); }); }, []);
  async function addRepo() {
    await run("选择仓库", async () => {
      const path = await open({directory:true,multiple:false,title:"选择 Git 仓库目录"});
      if (typeof path !== "string") return;
      setPending({
        title:"添加本地仓库",label:"信任并添加",
        details:path + "\n\n只添加你信任的仓库。Git 会沿用系统配置，后续操作可能触发 hooks、SSH 或凭据助手。",
        action:async()=>{ await applySettings(report(await git.add(path),path)); setNotice({kind:"success",text:"仓库已添加"}); }
      });
    });
  }
  async function mutate(label: string, action: () => Promise<Reply<null>>, clearMessage = false) {
    if (!id) return;
    invalidateRelated();
    let failure: unknown;
    try { report(await action(), id); if(clearMessage) setMessage(""); }
    catch(e){failure=e;}
    try { await refresh(id); }
    catch(e){ if (!failure) failure=new Error(label+"已成功，但刷新状态失败："+(e instanceof Error ? e.message : String(e))); }
    if (failure) throw failure;
    setNotice({kind:"success",text:label + "完成"});
  }
  function stage(paths: string[], unstage: boolean) {
    if (!id) return;
    void run(unstage ? "取消暂存" : "暂存", () => mutate(unstage?"取消暂存":"暂存",()=>git.stage(id,paths,unstage)));
  }
  function commit() {
    if(!id || !status?.branch || !message.trim() || !stagedRows.length || conflictRows.length || locked) return;
    const snapshot=status, msg=message;
    setPending({title:"确认提交",label:"提交",details:repo!.path+"\n分支："+snapshot.branch+"\nHEAD："+short(snapshot.oid)+"\n\n将提交全部 "+stagedRows.length+" 个已暂存文件：\n"+stagedRows.map(c=>c.path).join("\n")+"\n\n"+msg,
      action:()=>mutate("提交",()=>git.commit(id,msg,snapshot),true)});
  }
  function readDetachedTargets(){
    if(!id||locked||!status?.oid||status.branch)return;
    void run("读取可推送分支",async()=>{
      const targets=report(await git.detachedTargets(id),id);
      if(!targets)throw new Error("未返回远端分支");
      setDetachedTargets(targets);setDetachedRef("");
    });
  }
  function previewDetached(){
    if(!id||locked||!status?.oid||status.branch||!detachedRef||(status.changes.length>0&&!message.trim()))return;
    const ref=detachedRef,msg=message;
    void run("预检游离 HEAD 发布",async()=>{
      const plan=report(await git.previewDetached(id,ref),id);
      if(!plan)throw new Error("未返回发布计划");
      const details=repo!.path+"\n当前游离 HEAD："+plan.head+"\n目标："+plan.target.remote+" / "+plan.target.destination+"\n远端当前提交："+plan.target.oid+"\n"+plan.urls.join("\n")+"\n\n已有待推送提交："+plan.outgoing+" 个\n将暂存并提交全部 "+plan.changes.length+" 个当前修改（含未跟踪文件、筛选隐藏项；不包含忽略文件）：\n"+plan.changes.map(c=>(c.untracked?"[新文件] ":c.index+c.worktree+" ")+(c.originalPath?c.originalPath+" → ":"")+c.path).join("\n")+"\n\n"+(plan.changes.length?"提交说明："+msg+"\n\n":"")+"仅更新所选远端分支（非强制推送），保持 Detached HEAD。不修改父仓库的 Index 或提交。执行时复核 HEAD、Index、文件状态和远端版本；文件内容以执行时为准。若提交成功但推送失败，保留本地提交，可重新选择目标重试。";
      setPending({title:"确认游离 HEAD 提交并推送",label:plan.changes.length?"暂存、提交并推送":"推送已有提交",details,action:async()=>{
        invalidateRelated();
        let result;
        try{result=report(await git.publishDetached(id,ref,plan.fingerprint,msg),id);}
        catch(e){try{await refresh(id);}catch{}throw e;}
        if(!result){try{await refresh(id);}catch{}throw new Error("未返回发布结果；请检查 HEAD 和远端");}
        if(result.committed)setMessage("");
        let refreshError="";
        try{await refresh(id);}catch(e){refreshError="；状态刷新失败："+String(e);}
        if(result.verified){
          setLastPublished({oid:result.oid,remote:result.remote,destination:result.destination});
          setNotice({kind:refreshError?"error":"success",text:"远端已验证："+result.remote+"/"+result.destination.replace("refs/heads/","")+" = "+short(result.oid)+" · HEAD 已同步，无需重新 checkout"+refreshError});
        }else{
          setNotice({kind:"error",text:(result.committed?"本地提交已保留 "+short(result.oid)+"；":"")+(result.pushed?"推送已执行但未验证：":"未确认推送成功：")+(result.warning??"请检查日志")+refreshError});
          setLogsOpen(true);
        }
      }});
    });
  }
  function push() {
    if(!id || !status?.oid || !remote) return;
    const oid=status.oid;
    void run("检查推送目标",async()=>{
      const target=report(await git.pushTarget(id,remote),id);
      if(!target) throw new Error("没有推送目标");
      setPending({title:"确认推送",label:"推送",details:repo!.path+"\nHEAD："+oid+"\n"+target.branch+" → "+target.remote+"/"+target.destination+"\n远端："+target.urls.join("\n")+(target.setUpstream?"\n\n首次推送：同时设置上游跟踪分支。":""),
        action:()=>mutate("推送",()=>git.push(id,target,oid))});
    });
  }
  function pull() {
    if(!id || !status) return;
    const snapshot=status;
    setPending({title:"确认 Fast-forward Pull",label:"拉取",details:repo!.path+"\n"+snapshot.branch+" ← "+snapshot.upstreamRemote+"/"+snapshot.upstreamRef+"\n只允许 fast-forward；分叉时停止，不自动合并或 rebase。",
      action:()=>mutate("拉取",()=>git.pull(id,snapshot))});
  }
  function chooseTab(next:typeof tab) {
    if(!id || locked || next===tab)return;
    setTab(next);if(loadedPages.current.has(next))return;
    if(next==="branches")void run("读取分支",()=>loadBranches(id));
    if(next==="history")void run("读取历史",()=>loadHistory(id));
    if(next==="manifest")void run("扫描版本清单",()=>loadManifest(id));
    if(next==="submodules")void run("读取 Submodule",()=>loadSubmodules(id));
    if(next==="diff"&&(!["compare","commit"].includes(diffRequest.mode)||diffRequest.right.trim())&&(diffRequest.mode!=="compare"||diffRequest.left.trim()))void run("读取差异",()=>loadDiff(id,diffRequest));
  }
  function findCommit(input:string) {
    if(!id)return;
    void run("定位提交",async()=>{
      const c=report(await git.findCommit(id,input),id);
      if(!c)throw new Error("未返回提交");
      setCommitPreview(c);setNotice({kind:"success",text:"已定位 "+short(c.oid)+"（HEAD 不变）"});
    });
  }
  function locateHead() {
    if(!id||!status?.oid)return;
    const oid=status.oid;
    setTab("history");
    void run("定位 HEAD",async()=>{
      const c=report(await git.findCommit(id,oid),id);
      setCommitPreview(c);
      if(!loadedPages.current.has("history"))await loadHistory(id);
    });
  }
  function requestSwitch(mode:SwitchMode,oid:string,reference:string|null,name:string|null) {
    if(!id||!status||status.changes.length)return;
    const request:SwitchRequest={mode,oid,reference,name,currentBranch:status.branch,currentOid:status.oid};
    const title=mode==="detach"?"确认切换至 Detached HEAD":mode==="tracking"?"确认创建远程跟踪分支":mode==="create"?"确认创建本地分支":"确认切换分支";
    const explanation=mode==="detach"?"切换后处于游离 HEAD，不会创建分支。建议创建分支来保留后续工作。":mode==="tracking"?"创建本地分支并设置远程跟踪关系。不会 Fetch 或 Push。":"不会删除、覆盖已有分支，也不会自动 stash 或 reset。";
    setPending({title,label:"确认切换",details:repo!.path+"\n当前："+(status.branch??"Detached HEAD")+" · "+short(status.oid)+"\n目标："+(name??reference??"Detached HEAD")+"\nOID："+oid+"\n\n"+explanation+(status.branch===null?"\n当前为 Detached HEAD；如果当前提交未被引用，请先创建分支以保留。":""),action:()=>mutate("版本切换",()=>git.switchVersion(id,request),true)});
  }
  async function copyOid(oid:string) {
    try { await navigator.clipboard.writeText(oid); setNotice({kind:"success",text:"OID 已复制"}); }
    catch { setNotice({kind:"error",text:"剪贴板不可用，请手动选择完整 OID 复制。"}); }
  }
  function previewSubmodules(request:SubmoduleRequest) {
    if(!id)return;
    void run("Submodule 预检",async()=>{
      const plan=report(await git.submodulePlan(id,request),id);
      if(!plan)throw new Error("没有返回预检结果");
      setSubPlan(plan);setSubReport(null);
      if(plan.blockers.length){setNotice({kind:"error",text:"预检阻止操作："+plan.blockers[0]});return;}
      const title=actionName(request.action);
      const targets=plan.targets.map(t=>t.key+"\n  父 HEAD: "+(t.headOid??"—")+"\n  Index 目标: "+(t.indexOid??"—")+"\n  Actual: "+(t.actualOid??"未初始化")+"\n  声明 URL: "+(t.declaredUrl??"未知")+"\n  配置 URL: "+(t.configuredUrl??"未登记")+"\n  Fetch URL: "+(t.fetchUrls.join(", ")||"未知")+(t.childrenUnknown?"\n  子树未知":"")).join("\n\n");
      setPending({title:"确认 "+title,label:title,details:repo!.path+"\n范围："+(request.key??"整个仓库")+(request.recursive?" · 包含后代":" · 不递归")+"\n\n"+plan.warnings.join("\n")+"\n\n"+targets,action:async()=>{
        invalidateRelated();
        let data:SubmoduleReport|null=null;
        let failure:unknown;
        try{data=report(await git.runSubmodules(id,request,plan.fingerprint),id);}
        catch(e){failure=e;}
        try{await refresh(id);}catch(e){if(!failure)failure=e;}
        if(data){setSubReport(data);if(failure&&data.tree)setSubTree(data.tree);}
        if(failure)throw failure;
        if(!data)throw new Error("没有返回执行结果");
        setNotice({kind:data.success?"success":"error",text:data.success?title+"完成 · "+data.steps.length+" 个节点":data.error??"部分操作失败，检查节点与日志"});
        if(!data.success)setLogsOpen(true);
      }});
    });
  }
  function upgradeSubmodule(key:string){
    if(!id||locked)return;
    void run("预检远端版本",async()=>{
      const p=report(await git.previewUpgrade(id,key),id);
      if(!p)throw new Error("没有升级计划");
      setPending({title:"升级子模块至已 Fetch 的远端版本",label:"确认升级",details:repo!.path+"\n"+p.key+"\n"+p.remote+" · "+p.reference+"\n"+p.urls.join("\n")+"\n实际 HEAD "+p.currentOid+" → "+p.targetOid+"\n\n只切换当前子模块为 detached HEAD；不自动 Fetch、递归升级、暂存或提交父仓库。后代 gitlink 可能需要恢复。",action:()=>mutate("子模块升级",()=>git.applyUpgrade(id,key,p.fingerprint))});
    });
  }
  function openSubmoduleRepo(key:string,comparison?:DiffRequest){
    if(!id||locked)return;
    const node=flattenSubmodules(subTree?.nodes??[]).find(n=>n.key===key&&n.initialized);
    const registered=node?settings.repos.find(r=>normalizedRepoPath(r.path)===normalizedRepoPath(node.diskPath)):undefined;
    if(registered&&!comparison){selectWorkspace(registered.id);return;}
    if(registered&&comparison){void run("打开已登记子模块并比较",async()=>{const data=report(await git.select(registered.id),registered.id);await applySettings(data,"changes");setComparison(null);setTab("diff");setDiffRequest(comparison);await loadDiff(registered.id,comparison);});return;}
    setPending({title:comparison?"打开子模块并比较":"打开子模块仓库",label:"打开",details:repo!.path+"\n"+key+"\n\n将这个已初始化的子模块加入仓库列表并切换操作目标；不改变 Git HEAD。"+(comparison?"\n父 Index 目标 → 实际 HEAD\n"+comparison.left+" → "+comparison.right:""),action:async()=>{
      const data=report(await git.openSubmoduleRepo(id,key),id);
      if(!data?.selected)throw new Error("未返回子模块仓库");
      await applySettings(data,comparison?"changes":undefined);
      if(comparison){
        setComparison(null);
        setTab("diff");setDiffRequest(comparison);await loadDiff(data.selected,comparison);
      }
      setNotice({kind:"success",text:comparison?"已打开子模块并比较":"已打开子模块仓库"});
    }});
  }
  async function copySubText(value:string) {
    try{await navigator.clipboard.writeText(value);setNotice({kind:"success",text:"已复制"});}
    catch{setNotice({kind:"error",text:"剪贴板不可用，请手动选择文本复制。"});}
  }
  function confirm() {
    if(!pending) return;
    const current=pending; setPending(null); void run(current.title,current.action);
  }
  useEffect(() => {
    const handler = (e: KeyboardEvent) => {
      if(e.key==="F5"){ e.preventDefault(); if(id && !locked) void run("刷新",async()=>{invalidateRelated();await refresh(id);setNotice({kind:"success",text:"状态已刷新"});}); }
      if(e.ctrlKey&&e.key.toLowerCase()==="p"){e.preventDefault();if(!locked){const el=document.querySelector<HTMLInputElement>("[data-quick-search]");if(el)el.focus();else if(id){chooseTab("history");setTimeout(()=>document.querySelector<HTMLInputElement>("[data-quick-search]")?.focus(),100);}}}
      if(e.ctrlKey&&e.key==="Enter"&&tab==="changes"){e.preventDefault();commit();}
      if(e.altKey&&/^[1-6]$/.test(e.key)){e.preventDefault();chooseTab((["changes","branches","history","submodules","diff","manifest"] as const)[Number(e.key)-1]);}
      if(e.key==="Escape"&&pending){e.preventDefault();setPending(null);}
      if(e.key.toLowerCase()==="o" && e.ctrlKey){e.preventDefault(); if(!locked) void addRepo();}
    };
    window.addEventListener("keydown",handler);return ()=>window.removeEventListener("keydown",handler);
  });
  const returnedLinks=returnedFrom&&repo?status?.changes.filter(c=>c.submodule&&(normalizedRepoPath(repo.path+"/"+c.path)===normalizedRepoPath(returnedFrom)||isRepoAncestor(repo.path+"/"+c.path,returnedFrom)))??[]:[];
  const pullEnabled=!!status?.branch && !!status?.oid && !!status?.upstreamRemote && !!status?.upstreamRef && status.remotes.includes(status.upstreamRemote) && status.changes.length===0;
  return <div className="app">
    <header className="toolbar">
      <div className="brand"><span className="brand-mark">GN</span><strong>GitNest</strong></div>
      <div className="target"><strong>{repo?.name ?? "未选择仓库"}</strong><small title={repo?.path}>{repo?.path ?? "本地版本管理"}</small></div>
      <div className="toolbar-actions">
        {parentRepo&&<button className="parent-return" disabled={locked} title={"返回 "+parentRepo.path+" 的 Changes，检查子模块版本指针；不自动暂存"} onClick={()=>selectWorkspace(parentRepo.id,"changes",repo?.path)}>↑ 返回上级</button>}
        <label className="remote-label">Remote <select aria-label="远端" value={remote} disabled={locked || !status?.remotes.length} onChange={e=>setRemote(e.target.value)}><option value="" disabled>无远端</option>{status?.remotes.map(r=><option key={r}>{r}</option>)}</select></label>
        <button disabled={locked || !id || !remote || !status} onClick={()=>void run("Fetch",()=>mutate("Fetch",()=>git.fetch(id!,remote)))}>Fetch</button>
        <button title="工作区必须干净且已配置上游" disabled={locked || !pullEnabled} onClick={pull}>Pull</button>
        <button disabled={locked || !status?.branch || !status?.oid || !remote} onClick={push}>Push</button>
        <button title="刷新当前仓库 (F5)。外部修改后请刷新；切换窗口不会主动读取。" disabled={locked || !id} onClick={()=>void run("刷新",async()=>{invalidateRelated();await refresh(id!);setNotice({kind:"success",text:"状态已刷新"});})}>刷新</button>
      </div>
    </header>
    <div className={"workspace layout-"+layout}>
      <aside className="sidebar">
        <div className="section-title"><h2>仓库</h2><button className="add" disabled={locked} onClick={()=>void addRepo()} title="添加仓库 (Ctrl+O)">＋</button></div>
        <input className="repo-filter" type="search" placeholder="搜索仓库…" value={repoQuery} onChange={e=>setRepoQuery(e.target.value)} aria-label="搜索仓库"/>
        <div className="repo-list">
          {settings.repos.filter(r=>(r.name+" "+r.path).toLowerCase().includes(repoQuery.toLowerCase())).map(r=><div className={"repo-item "+(r.id===id?"active":"")} key={r.id}>
            <button disabled={locked} className="repo-select" aria-current={r.id===id?true:undefined} onClick={()=>selectWorkspace(r.id)}><span className="repo-icon">◇</span><span><strong>{r.name}{r.id!==id&&workspaceCache.current.get(r.id)?.stale&&<span className="repo-stale"> · 待刷新</span>}</strong><small title={r.path}>{r.path}</small></span></button>
            <button title="仅从列表移除，不删除磁盘文件" className="remove" disabled={locked} onClick={()=>setPending({title:"从列表移除仓库",label:"移除",details:r.path+"\n不会删除磁盘文件。",action:async()=>{await applySettings(report(await git.remove(r.id),r.path));}})}>×</button>
          </div>)}
          {!settings.repos.length && <div className="sidebar-empty">尚未添加仓库</div>}
        </div>
        <div className="sidebar-bottom">GitNest v0.3.0 · M5</div>
      </aside>
      <main className="main">
        <div className="main-heading"><div><h1>{tab==="changes"?"Changes":tab==="branches"?"Branches":tab==="history"?"History":tab==="diff"?"Diff":tab==="manifest"?"Versions":"Submodules"}</h1><span className="muted">{repo?.name ?? "Local repositories"}</span></div>
          {status && <div className="head-summary"><span className={status.branch?"branch":"branch detached"}>{status.branch ?? "Detached HEAD"}</span><code title={status.oid ?? ""}>{short(status.oid)}</code><span className="muted">↑ {status.ahead ?? "—"} ↓ {status.behind ?? "—"}</span></div>}
        </div>
        {repo&&<nav className="workspace-tabs" aria-label="工作区页面">{(["changes","branches","history","submodules","diff","manifest"] as const).map(t=><button key={t} disabled={locked} className={tab===t?"active":""} onClick={()=>chooseTab(t)}>{t==="changes"?"Changes":t==="branches"?"Branches":t==="history"?"History":t==="diff"?"Diff":t==="manifest"?"Versions":"Submodules"}</button>)}<select className="layout-select" aria-label="工作区布局" title="工作区布局" value={layout} onChange={e=>setLayout(e.target.value as typeof layout)}><option value="standard">标准</option><option value="compact">紧凑</option><option value="focus">宽编辑区</option></select></nav>}
        {!repo ? <div className="welcome"><span className="welcome-icon">◇</span><h2>打开你的 Git 工程</h2><p>添加已有本地仓库，查看状态并管理暂存与提交。</p><button className="primary" disabled={locked} onClick={()=>void addRepo()}>添加仓库</button></div> :
          tab==="manifest"?<ManifestView key={id} manifest={manifest} disabled={locked} onGenerate={()=>void run("扫描版本清单",()=>loadManifest(id!))} onSave={(format,content)=>void run("导出版本清单",async()=>{const path=await git.saveManifest(format,content);if(path)setNotice({kind:"success",text:"已保存 "+path});})} onCopy={s=>void copySubText(s)}/>: 
          tab==="submodules"?<SubmodulesView key={id} tree={subTree} selected={selectedSub} onSelect={setSelectedSub} onPlan={previewSubmodules} plan={subPlan} report={subReport} disabled={locked}/>: 
          !status ? <div className="welcome"><h2>{busy?"正在读取仓库…":"无法读取仓库状态"}</h2><p>{busy?"请稍候。":"查看下方错误信息，或刷新重试。"}</p></div> :
          tab==="diff"?<DiffView key={id} request={diffRequest} onRequest={changeDiff} listing={diffListing} file={diffFile} preview={diffPreview} onCompare={()=>void run("读取差异",()=>loadDiff(id!,diffRequest))} onSelect={selectDiff} disabled={locked} comparison={comparison} onComparisonTarget={selectComparison} onManual={()=>setComparison(null)} fileView={fileView} onFileView={setFileView}/>:
          tab==="branches"?<BranchesView key={id+":"+(status.branch??"detached")+":"+(status.oid??"unborn")} listing={branchListing} status={status} selected={branchPreview} onSelect={b=>{setBranchPreview(b);}} disabled={locked} selection={branchSelection} onSelection={setBranchSelection} onCompare={openComparison}/>:
          tab==="history"?<HistoryView key={id} commits={commits} nextOffset={nextOffset} selected={commitPreview} onSelect={c=>{setCommitPreview(c);}} onFind={findCommit} onMore={()=>{if(id&&nextOffset!==null)void run("加载历史",()=>loadHistory(id,nextOffset));}} disabled={locked}/>:
          <div className="changes" key={id}><div className="changes-file-controls"><FileViewToggle mode={fileView} onChange={setFileView}/></div>
            <FileFilter query={fileQuery} scope={fileScope} custom={customSuffix} onChange={filterFiles} count={visibleStaged.length+visibleWork.length+visibleNew.length+visibleConflicts.length} total={stagedRows.length+workRows.length+newRows.length+conflictRows.length}/>
            {returnedFrom&&<section className="return-summary"><div><strong>已返回上级仓库</strong><button className="small" onClick={()=>setReturnedFrom(null)}>关闭</button></div><p className="hint" title={returnedFrom}>{returnedLinks.length?"检测到相关子模块状态变化。检查并暂存相应 gitlink 后，再提交父仓库。":"当前未检测到对应子模块状态变化。如果是多级子模块，请先检查中间层父仓库是否已提交其 gitlink。"}</p>{returnedLinks.map(c=><button key={c.path} className="small" onClick={()=>filterFiles(c.path,"all","")}>定位 {c.path}</button>)}</section>}
            {hiddenStaged>0&&<p className="warning">筛选隐藏了 {hiddenStaged} 个已暂存文件；Commit 仍提交全部 {stagedRows.length} 个文件。</p>}
            <div className="summary"><div><strong>{stagedRows.length}</strong><span>已暂存</span></div><div><strong>{workRows.length}</strong><span>未暂存</span></div><div><strong>{newRows.length}</strong><span>未跟踪</span></div><div><strong className={conflictRows.length?"danger":""}>{conflictRows.length}</strong><span>冲突</span></div></div>
            <FileGroup mode={fileView} searching={searching} title="已暂存" rows={visibleStaged} index selected={selectedStaged} setSelected={setSelectedStaged} disabled={locked} action={p=>stage(p,true)} onDiff={c=>openDiff({...defaultDiff(),mode:"staged"},c.path)}/>
            <FileGroup mode={fileView} searching={searching} title="未暂存" rows={visibleWork} index={false} selected={selectedWork} setSelected={setSelectedWork} disabled={locked} action={p=>stage(p,false)} onDiff={c=>openDiff(defaultDiff(),c.path)}/>
            <FileGroup mode={fileView} searching={searching} title="未跟踪" rows={visibleNew} index={false} selected={selectedUntracked} setSelected={setSelectedUntracked} disabled={locked} action={p=>stage(p,false)} onDiff={c=>openDiff(defaultDiff(),c.path)}/>
            {!!conflictRows.length && <FileGroup mode={fileView} searching={searching} title="冲突 · 请在终端解决" rows={visibleConflicts} index={false} selected={[]} setSelected={()=>{}} disabled/>}
          </div>}
      </main>
      <aside className="details">
        <h2>当前操作目标</h2>
        <dl><dt>仓库</dt><dd title={repo?.path}>{repo?.name ?? "—"}</dd><dt>分支</dt><dd>{status ? status.branch ?? "Detached HEAD":"—"}</dd><dt>HEAD</dt><dd className="mono oid">{status?.oid ?? "—"}</dd><dt>上游</dt><dd>{status?.upstream ?? (status?.upstreamRemote && status?.upstreamRef ? status.upstreamRemote+"/"+status.upstreamRef : "未配置")}</dd></dl>
        {tab==="manifest"&&repo?<div className="version-details"><h2>版本清单</h2><p className="hint">记录当前仓库及递归子模块实际版本，不会自动 stage、提交或上传。未知子树和本地修改会在清单中标记。</p><p className="hint">快捷键：Ctrl+P 搜索 · Alt+1～6 切换页面 · F5 刷新 · Ctrl+Enter 提交确认。</p></div>:tab==="diff"&&repo?<DiffDetails listing={diffListing} file={diffFile} preview={diffPreview} disabled={locked} copy={s=>void copySubText(s)}/>:tab==="submodules"&&repo?<SubmoduleDetails key={selectedSub??"none"} node={flattenSubmodules(subTree?.nodes??[]).find(n=>n.key===selectedSub)??null} disabled={locked} onPlan={previewSubmodules} copy={s=>void copySubText(s)} openRepo={openSubmoduleRepo} upgrade={upgradeSubmodule} compare={(key,left,right)=>openSubmoduleRepo(key,{...defaultDiff(),mode:"compare",left,right})}/>:tab!=="changes"&&status?<VersionDetails key={((tab==="branches"?branchPreview?.reference:commitPreview?.oid)??"none")+":"+tab} branch={tab==="branches"?branchPreview:null} commit={tab==="history"?commitPreview:null} status={status} locked={locked} switchTo={requestSwitch} copy={oid=>void copyOid(oid)} onHead={locateHead} onDiff={oid=>openDiff({...defaultDiff(),mode:"commit",right:oid})} onCompareHead={oid=>openDiff({...defaultDiff(),mode:"compare",left:oid,right:status.oid??""})}/>:<div className="commit-panel"><h2>提交</h2><label>提交说明<textarea value={message} onChange={e=>setMessage(e.target.value)} placeholder="描述本次改动…" disabled={locked || !status} rows={5}/></label>
          <div className="commit-count">将提交全部 {stagedRows.length} 个已暂存文件{hiddenStaged>0?"（含 "+hiddenStaged+" 个隐藏文件）":""}</div>
          <button className="primary full" disabled={locked || !status?.branch || !message.trim() || !stagedRows.length || !!conflictRows.length} onClick={commit}>Commit</button>
          {status && !status.branch && <section className="detached-publish">
            <h2>Detached HEAD 发布</h2>
            <p className="hint">将全部当前修改提交，并推送至明确选择的远端分支。保持游离 HEAD；父仓库需另行提交子模块指针。</p>
            {lastPublished?.oid===status.oid&&!status.changes.length&&<div className="published-summary"><strong>上次发布已验证</strong><span>{lastPublished.remote}/{lastPublished.destination.replace("refs/heads/","")} · {short(lastPublished.oid)}</span><p>当前 HEAD 已是该次发布的提交，不需要重新 checkout 远端分支。</p>{parentRepo&&<button className="primary" disabled={locked} onClick={()=>selectWorkspace(parentRepo.id,"changes",repo?.path)}>返回上级检查指针</button>}</div>}
            <button disabled={locked||!status.oid} onClick={readDetachedTargets}>{detachedTargets?"重新读取候选分支":"读取可推送分支"}</button>
            {detachedTargets&&<><label>目标远端分支<select aria-label="Detached HEAD 推送目标" value={detachedRef} disabled={locked} onChange={e=>setDetachedRef(e.target.value)}><option value="">请选择远端分支</option>{detachedTargets.map(t=><option key={t.reference} value={t.reference}>{t.reference.replace("refs/remotes/","")} · {t.direct?"直接指向":"祖先 / 待推送提交"}</option>)}</select></label>
            {!detachedTargets.length&&<p className="warning">没有可快进的候选分支；请先 Fetch 并检查版本。</p>}
            <button className="primary full" disabled={locked||!detachedRef||!!conflictRows.length||!!status.changes.length&&!message.trim()} onClick={previewDetached}>{status.changes.length?"暂存、提交并推送…":"推送游离 HEAD…"} </button></>}
            <p className="hint">预检会在线确认远端分支未变化；分叉、冲突或嵌套子模块修改会阻止操作。</p>
          </section>}
          {status && !pullEnabled && <p className="hint">Pull：需要干净工作区、有效 HEAD 和已配置上游。</p>}
        </div>}
      </aside>
    </div>
    <footer className={"statusbar "+notice.kind}><span className="status-dot"/><span className="notice" title={notice.text}>{busy ? busy+" · 执行中…" : notice.text}</span>{lastRefresh&&<span className="last-refresh" title="上次读取仓库状态时间；切换仓库/页签优先使用会话缓存。外部修改请按 F5。">{cachedView?"缓存 · ":""}状态 {lastRefresh}</span>}<button onClick={()=>setLogsOpen(!logsOpen)}>{logsOpen?"收起":"展开"}日志 ({logs.length})</button></footer>
    {logsOpen && <div className="log-panel"><div className="log-header"><strong>Git 操作日志</strong><button disabled={!!busy} onClick={()=>setLogs([])}>清空</button></div>{!logs.length && <p className="muted">没有命令日志</p>}{logs.map((l,i)=><div className="log-entry" key={i}><div><span className={l.exitCode===0?"good":"danger"}>{l.exitCode===0?"OK":"EXIT "+(l.exitCode??"—")}</span> <span>{l.time} · {l.durationMs}ms</span> <code>{l.command}</code></div><small>{l.repo}</small>{l.output && <pre>{l.output}</pre>}</div>)}</div>}
    {pending && <div className="modal-backdrop" role="presentation"><section className="modal" role="dialog" aria-modal="true" aria-label={pending.title}><h2>{pending.title}</h2><pre>{pending.details}</pre><div className="modal-actions"><button onClick={()=>setPending(null)}>取消</button><button className="primary" onClick={confirm}>{pending.label}</button></div></section></div>}
  </div>;
}

