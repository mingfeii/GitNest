import { graphRows } from "./experience";
import { useMemo, useState } from "react";
import { fuzzyMatch, branchComparison, branchEndpoint, headEndpoint } from "./types/git";
import type { BranchInfo, BranchListing, CommitInfo, Status, SwitchMode, ComparisonPlan } from "./types/git";

export const shortOid = (oid: string) => oid.slice(0, 12);
function candidateRank(b: BranchInfo) { return b.pointsAtHead ? 0 : b.reflogSource ? 1 : b.containsHead ? 2 : 3; }
export function BranchesView({ listing, status, selected, onSelect, disabled, selection, onSelection, onCompare }: {
  listing: BranchListing | null; status: Status; selected: BranchInfo | null; onSelect: (b: BranchInfo)=>void; disabled: boolean;
  selection:string[]; onSelection:(refs:string[])=>void; onCompare:(plan:ComparisonPlan)=>void;
}) {
  const [query,setQuery]=useState("");
  const [scope,setScope]=useState("all");
  const candidates=listing?.branches.filter(b=>b.pointsAtHead||b.containsHead||b.reflogSource)??[];
  const chosen=selection.flatMap(ref=>listing?.branches.find(b=>b.reference===ref)??[]);
  const plan=branchComparison(listing?.branches??[],selection);
  const candidate=(b:BranchInfo)=>b.pointsAtHead||b.containsHead||b.reflogSource;
  function compareHead(b:BranchInfo){if(status.oid)onCompare({base:headEndpoint(status.oid),targets:[branchEndpoint(b)]});}
  const rows=(listing?.branches??[]).filter(b=>fuzzyMatch(b.name,query)&&(scope==="all"||(scope==="local"&&!b.remote)||(scope==="remote"&&b.remote)||(scope==="candidates"&&(b.pointsAtHead||b.containsHead||b.reflogSource))));
  if (!status.branch) rows.sort((a,b)=>candidateRank(a)-candidateRank(b)||a.name.localeCompare(b.name));
  return <div className="version-view">
    {!status.branch && <section className="detached-panel">
      <strong>Detached HEAD · {status.oid ? shortOid(status.oid) : "无提交"}</strong>
      <p>提交不记录唯一归属分支。以下候选依据来自当前本地 refs 和 reflog，不会自动切换。</p>
      <div className="candidate-stats"><span>直接指向 <b>{candidates.filter(b=>b.pointsAtHead).length}</b></span><span>包含 HEAD <b>{candidates.filter(b=>b.containsHead).length}</b></span><span>Reflog 来源 <b>{candidates.filter(b=>b.reflogSource).length}</b></span></div>
      {listing?.reflogEvidence && <code className="reflog">{listing.reflogEvidence}</code>}
      {!!candidates.length&&status.oid&&<p>在候选分支行点击「HEAD → 分支」，比较当前提交与该分支在本地记录的最新版本；如需远端最新状态，请先 Fetch。</p>}
      {!candidates.length && <p>没有已知候选；可能是浅克隆、未 Fetch、分支被删除或 HEAD 尚未被引用。</p>}
    </section>}
    <div className="version-tools"><input type="search" data-quick-search placeholder="搜索分支…" value={query} onChange={e=>setQuery(e.target.value)} aria-label="搜索分支"/>
      <select aria-label="分支过滤" value={scope} onChange={e=>setScope(e.target.value)}><option value="all">全部分支</option><option value="local">本地</option><option value="remote">远程</option>{!status.branch&&<option value="candidates">HEAD 候选</option>}</select>
      <span className="muted">{rows.length} 个分支</span>
    </div>
    <section className="branch-compare-bar" aria-label="分支比较">
      <div className="branch-compare-actions"><strong>已选 {chosen.length} 个分支</strong>
        {chosen.length>0&&<label>基准 A <select aria-label="比较基准分支" value={chosen[0].reference} disabled={disabled} onChange={e=>onSelection([e.target.value,...selection.filter(ref=>ref!==e.target.value)])}>{chosen.map(b=><option value={b.reference} key={b.reference}>{b.name}</option>)}</select></label>}
        <button className="small" disabled={disabled||!selection.length} onClick={()=>onSelection([])}>清空</button>
        <button className="primary" disabled={disabled||!plan} onClick={()=>plan&&onCompare(plan)}>{chosen.length>2?`比较 ${chosen.length-1} 组` : "比较所选"}</button>
      </div>
      <p className="hint">{chosen.length<2?"勾选至少两个分支；首个勾选的分支默认为基准 A。":"基准 A → 其他所选分支。搜索或过滤不会清除选择。"}</p>
      {chosen.length>0&&<div className="branch-compare-chips">{chosen.map((b,i)=><button className="small" key={b.reference} title={`移除 ${b.name}`} disabled={disabled} onClick={()=>onSelection(selection.filter(ref=>ref!==b.reference))}>{i===0?"A · ":""}{b.name} ×</button>)}</div>}
    </section>
    <div className="version-list">
      {!listing ? <div className="empty-row">正在读取分支，或请刷新重试。</div> : !rows.length ? <div className="empty-row">没有匹配的分支。</div> : rows.map(b=><div className={"branch-row "+(selection.includes(b.reference)?"checked":"")} key={b.reference}>
      <input type="checkbox" aria-label={`选择比较 ${b.name}`} checked={selection.includes(b.reference)} disabled={disabled} onChange={e=>onSelection(e.target.checked?[...selection,b.reference]:selection.filter(ref=>ref!==b.reference))}/>
      <button className={"version-row "+(selected?.reference===b.reference?"selected":"")} disabled={disabled} onClick={()=>onSelect(b)}>
        <div className="version-main"><div className="version-name"><span className={b.remote?"ref-tag remote":"ref-tag"}>{b.remote?"REMOTE":"LOCAL"}</span><strong title={b.reference}>{b.name}</strong>{b.current&&<span className="ref-tag current">当前</span>}</div>
          <div className="version-sub">{b.upstream ? <span title={b.upstream}>跟踪 {b.upstream}</span>:!b.remote?<span>无上游</span>:<span>本地远端引用</span>}{b.tracking&&<span>{b.tracking}</span>}</div>
          {!status.branch&&<div className="candidate-labels">{b.pointsAtHead&&<span>直接指向</span>}{b.containsHead&&<span>包含 HEAD</span>}{b.reflogSource&&<span>Reflog 来源</span>}</div>}
        </div><code>{shortOid(b.oid)}</code>
      </button>{!status.branch&&status.oid&&candidate(b)&&<button className="small head-compare" disabled={disabled} title={b.pointsAtHead?"两个引用当前指向同一提交；可能没有文件差异":"以当前游离 HEAD 为基准比较候选分支"} onClick={()=>compareHead(b)}>HEAD → 分支</button>}</div>)}
    </div>
  </div>;
}
export function HistoryView({ commits, nextOffset, selected, onSelect, onFind, onMore, disabled }: {
  commits:CommitInfo[];nextOffset:number|null;selected:CommitInfo|null;onSelect:(c:CommitInfo)=>void;onFind:(q:string)=>void;onMore:()=>void;disabled:boolean;
}) {
  const [query,setQuery]=useState("");
  const [showGraph,setShowGraph]=useState(true);
  const graph=useMemo(()=>graphRows(commits),[commits]);
  const lanes=Math.max(1,...graph.map(g=>g.width));
  const renderGraph=showGraph&&lanes<=24;
  const x=(lane:number)=>8+lane*12;
  return <div className="version-view">
    <form className="version-tools" onSubmit={e=>{e.preventDefault();if(query.trim())onFind(query);}}>
      <input type="search" data-quick-search placeholder="输入 Commit ID 或完整分支名…" value={query} onChange={e=>setQuery(e.target.value)} aria-label="定位提交"/>
      <button type="submit" disabled={disabled||!query.trim()}>定位</button><label className="recursive-choice"><input type="checkbox" checked={showGraph} onChange={e=>setShowGraph(e.target.checked)}/>拓扑图</label>
    </form>
    {showGraph&&lanes>24&&<span className="hint">分支通道过多，已降级为历史列表。</span>}
    <div className="version-list">{commits.length===0?<div className="empty-row">暂无提交，或正在读取历史。</div>:commits.map((c,i)=><button key={c.oid} disabled={disabled} className={"version-row history-row "+(selected?.oid===c.oid?"selected":"")} onClick={()=>onSelect(c)}>
      {renderGraph?<svg className="commit-graph" width={lanes*12+8} height="64" viewBox={`0 0 ${lanes*12+8} 64`} aria-label="提交父节点连线">
        {graph[i].incoming&&<path d={`M ${x(graph[i].column)} 0 V 32`} stroke="#70b3df" strokeWidth="1.6" fill="none"/>}
        {graph[i].edges.map((e,j)=><path key={j} d={`M ${x(e.from)} ${e.parent?32:0} C ${x(e.from)} 39 ${x(e.to)} 40 ${x(e.to)} 64`} stroke={e.parent?"#70b3df":"#577a96"} strokeWidth="1.5" fill="none"/>)}
        <circle cx={x(graph[i].column)} cy={32} r="4" fill="#91d4ff" stroke="#182d40"/>
      </svg>:<div className="commit-dot"/>}<div className="version-main"><strong className="commit-subject" title={c.subject}>{c.subject || "(无标题)"}</strong><div className="version-sub"><span>{c.author}</span><span>{c.date}</span>{c.parents.length>1&&<span className="ref-tag">MERGE</span>}</div>{c.decorations&&<div className="decoration">{c.decorations}</div>}</div><code>{shortOid(c.oid)}</code>
    </button>)}
    {nextOffset!==null&&<button className="load-more" disabled={disabled} onClick={onMore}>加载更多提交</button>}</div>
  </div>;
}
export function VersionDetails({ branch, commit, status, locked, switchTo, copy, onHead, onDiff, onCompareHead }: {
  branch:BranchInfo|null;commit:CommitInfo|null;status:Status;locked:boolean;switchTo:(mode:SwitchMode,oid:string,reference:string|null,name:string|null)=>void;copy:(oid:string)=>void;onHead:()=>void;onDiff:(oid:string)=>void;onCompareHead:(oid:string)=>void;
}) {
  const [name,setName]=useState(branch?.suggestedLocal??"");
  const oid=branch?.oid??commit?.oid;
  const dirty=status.changes.length>0;
  return <div className="commit-panel version-details">
    <h2>{branch?"分支预览":commit?"提交预览":"版本预览"}</h2>
    {!oid?<><p className="hint">选择分支或提交，查看详细信息。仅选择不会改变 HEAD。</p>{status.oid&&<button disabled={locked} onClick={onHead}>定位当前 HEAD</button>}</>:<>
      {branch&&<><strong className="break-anywhere">{branch.name}</strong><code className="full-ref">{branch.reference}</code>{branch.current&&<span className="ref-tag current">当前分支</span>}{branch.upstream&&<span className="hint">跟踪 {branch.upstream}</span>}</>}
      {commit&&<><strong className="break-anywhere">{commit.subject||"(无标题)"}</strong><div className="hint">{commit.author} · {commit.date}</div>{commit.parents.length>0&&<><span className="hint">父提交 ({commit.parents.length})</span>{commit.parents.map(p=><code className="oid" key={p}>{p}</code>)}</>}{commit.decorations&&<span className="hint">{commit.decorations}</span>}</>}
      <span className="hint">完整 OID</span><code className="oid">{oid}</code><button disabled={locked} onClick={()=>copy(oid)}>复制 OID</button><button disabled={locked} onClick={()=>onDiff(oid)}>查看提交 Diff</button>{status.oid&&<button disabled={locked} onClick={()=>onCompareHead(oid)}>比较此版本 → 当前 HEAD</button>}
      {dirty&&<p className="warning">切换前请先处理所有未提交及未跟踪的更改。</p>}
      {branch&&!branch.remote&&<button className="primary" disabled={locked||dirty||branch.current} onClick={()=>switchTo("local",oid,branch.reference,null)}>切换到本地分支</button>}
      {branch?.remote&&<><label>本地跟踪分支名称<input value={name} onChange={e=>setName(e.target.value)} disabled={locked||dirty} placeholder="分支名称"/></label><button className="primary" disabled={locked||dirty||!name.trim()} onClick={()=>switchTo("tracking",oid,branch.reference,name.trim())}>创建并切换跟踪分支</button></>}
      {commit&&<><label>新本地分支名称<input value={name} onChange={e=>setName(e.target.value)} disabled={locked||dirty} placeholder="例如 debug/rtl"/></label><button className="primary" disabled={locked||dirty||!name.trim()} onClick={()=>switchTo("create",oid,null,name.trim())}>从此提交创建并切换分支</button><button disabled={locked||dirty||(!status.branch&&status.oid===oid)} onClick={()=>switchTo("detach",oid,null,null)}>切换至此提交 (Detached)</button><p className="hint">如果要保留后续修改，推荐创建本地分支。</p></>}
    </>}
  </div>;
}
