import {FileFilter} from "./FileFilter";
import {FileList,FileViewToggle} from "./FileList";
import type {FileViewMode} from "./FileList";
import {fileMatches} from "./experience";
import type {FileScope} from "./experience";
import {useMemo,useState,useRef} from "react";
import type {DiffRequest,DiffMode,DiffListing,DiffFile,DiffPreview,ComparisonPlan} from "./types/git";
import {parsePatch,pairPatch} from "./diff";
const labels:Record<DiffMode,string>={worktree:"Index → 工作区",staged:"HEAD → Index",compare:"版本 A → B",commit:"父提交 → 提交"};
const fileLabel=(file:DiffFile)=>file.originalPath?file.originalPath+" → "+file.path:file.path;
const previewMessages:Record<string,string>={
  "Binary file: only change status/statistics available.":"二进制文件：仅显示变化类型与统计。",
  "Binary file; preview unavailable.":"二进制文件，无法预览。",
  "Not a regular file; preview unavailable.":"非普通文件，不读取内容。",
  "Untracked file exceeds 512 KiB preview limit.":"未跟踪文件超过 512 KiB，无法预览。",
  "Untracked file content (not a Git patch).":"未跟踪文件的实际内容（不是 Git patch）。",
  "Non-UTF-8 file; preview unavailable.":"非 UTF-8 文件，无法预览。",
  "Patch exceeds 512 KiB preview limit; use Git CLI.":"差异超过 512 KiB，请在终端查看。",
  "Patch exceeds 10000 lines; use Git CLI.":"差异超过 10000 行，请在终端查看。",
  "Non-UTF-8 patch; preview unavailable.":"差异包含非 UTF-8 文本，无法预览。",
  "Binary or non-text patch; preview unavailable.":"二进制或非文本差异，无法预览。",
  "Unmerged file; use Git CLI to inspect the conflict.":"文件尚有冲突，请在终端查看合并差异。"
};
const visual=(s:string)=>s.replace(/\r/g,"␍");
export function DiffView({request,onRequest,listing,file,preview,onCompare,onSelect,disabled,comparison,onComparisonTarget,onManual,fileView,onFileView}:{request:DiffRequest;onRequest:(r:DiffRequest)=>void;listing:DiffListing|null;file:DiffFile|null;preview:DiffPreview|null;onCompare:()=>void;onSelect:(f:DiffFile)=>void;disabled:boolean;comparison:ComparisonPlan|null;onComparisonTarget:(index:number)=>void;onManual:()=>void;fileView:FileViewMode;onFileView:(mode:FileViewMode)=>void}){
  const scrollRef=useRef<HTMLDivElement>(null);
  const [filter,setFilter]=useState("");
  const [scope,setScope]=useState<FileScope>("all");
  const [custom,setCustom]=useState("");
  const [side,setSide]=useState(true);
  const lines=useMemo(()=>parsePatch(preview?.kind==="patch"?preview.text:""),[preview]);
  const pairs=useMemo(()=>side?pairPatch(lines):[],[side,lines]);
  const rows=useMemo(()=>listing?.files.filter(f=>fileMatches(f.path,f.originalPath,filter,scope,custom))??[],[listing,filter,scope,custom]);
  function jump(direction:number){
    const box=scrollRef.current;if(!box)return;
    const hunks=Array.from(box.querySelectorAll<HTMLElement>("[data-hunk]"));
    const top=box.getBoundingClientRect().top;
    const target=direction>0?hunks.find(h=>h.getBoundingClientRect().top>top+40):hunks.slice().reverse().find(h=>h.getBoundingClientRect().top<top-5);
    if(target)box.scrollTo({top:box.scrollTop+target.getBoundingClientRect().top-top-30});
  }
  const change=(part:Partial<DiffRequest>)=>onRequest({...request,...part});
  // Reuse the same patch elements when unrelated controls or app state change.
  const patchTable=useMemo(()=>side?<table className="diff-table side"><thead><tr><th colSpan={2}>A · 原版本</th><th colSpan={2}>B · 新版本</th></tr></thead><tbody>{pairs.map((p,i)=>p.meta!==undefined?<tr key={i} className="diff-meta" data-hunk={p.meta.startsWith("@@ ")?true:undefined}><td colSpan={4}>{visual(p.meta)}</td></tr>:<tr key={i}><td className="line-no">{p.left?.old??""}</td><td className={"diff-code "+(p.left?.kind??"blank")}>{visual(p.left?.text??"")}</td><td className="line-no">{p.right?.next??""}</td><td className={"diff-code "+(p.right?.kind??"blank")}>{visual(p.right?.text??"")}</td></tr>)}</tbody></table>:
        <table className="diff-table unified"><thead><tr><th>A</th><th>B</th><th>Git patch</th></tr></thead><tbody>{lines.map((l,i)=>l.kind==="meta"?<tr key={i} className="diff-meta" data-hunk={l.text.startsWith("@@ ")?true:undefined}><td colSpan={3}>{visual(l.text)}</td></tr>:<tr key={i}><td className="line-no">{l.old??""}</td><td className="line-no">{l.next??""}</td><td className={"diff-code "+l.kind}>{(l.kind==="delete"?"-":l.kind==="add"?"+":" ")+visual(l.text)}</td></tr>)}</tbody></table>,[side,pairs,lines]);
  return <div className="diff-view">
    {comparison&&<div className="comparison-navigation">
      <div className="comparison-base"><span className="hint">基准 A</span><strong title={comparison.base.revision}>{comparison.base.label}</strong></div>
      <span aria-hidden="true">→</span>
      <label className="comparison-target">目标 B <select aria-label="选择比较目标" value={request.right} disabled={disabled} onChange={e=>onComparisonTarget(comparison.targets.findIndex(t=>t.revision===e.target.value))}>{comparison.targets.map((t,i)=><option key={t.revision} value={t.revision}>{i+1}/{comparison.targets.length} · {t.label}</option>)}</select></label>
      <button className="small" disabled={disabled} onClick={onManual}>手动比较</button>
    </div>}
    <div className="diff-controls">
      {!comparison&&<><select aria-label="比较模式" value={request.mode} disabled={disabled} onChange={e=>change({mode:e.target.value as DiffMode,parent:0})}>{Object.entries(labels).map(([v,t])=><option value={v} key={v}>{t}</option>)}</select>
      {request.mode==="compare"&&<input aria-label="版本 A" placeholder="A：分支或 commit" value={request.left} disabled={disabled} onChange={e=>change({left:e.target.value})}/>}
      {(request.mode==="compare"||request.mode==="commit")&&<input aria-label="版本 B / 提交" placeholder="B：分支或 commit" value={request.right} disabled={disabled} onChange={e=>change({right:e.target.value,parent:0})}/>}</>}
      <label className="recursive-choice"><input type="checkbox" checked={request.ignoreWhitespace} disabled={disabled} onChange={e=>change({ignoreWhitespace:e.target.checked})}/>忽略空白</label>
      <button className="primary" disabled={disabled||(request.mode==="compare"&&!request.left.trim())||((request.mode==="compare"||request.mode==="commit")&&!request.right.trim())} onClick={onCompare}>比较</button>
    </div>
    {request.mode==="commit"&&!!listing?.parents.length&&<label className="diff-parent">父提交 <select disabled={disabled} value={request.parent} onChange={e=>change({parent:Number(e.target.value)})}>{listing.parents.map((p,i)=><option key={p} value={i}>Parent {i+1} · {p.slice(0,12)}</option>)}</select></label>}
    {listing&&<div className="diff-direction"><code title={listing.left}>{listing.left}</code><span>→</span><code title={listing.right}>{listing.right}</code></div>}
    <div className="diff-file-panel">
      <div className="diff-list-heading"><strong>文件 {rows.length}/{listing?.files.length??0}</strong><FileFilter query={filter} scope={scope} custom={custom} count={rows.length} total={listing?.files.length??0} onChange={(q,s,c)=>{setFilter(q);setScope(s);setCustom(c);}}/><FileViewToggle mode={fileView} onChange={onFileView}/></div>
      <div className="diff-file-list">{<FileList entries={rows} mode={fileView} searching={!!filter.trim()||scope!=="all"} revealPath={file?.path} getKey={f=>f.path+"\0"+f.originalPath+"\0"+f.status} renderFile={(f,name)=><button className={"diff-file "+(file?.path===f.path&&file?.status===f.status?"selected":"")} disabled={disabled} onClick={()=>onSelect(f)}><span className={"file-code code-"+f.status[0]}>{f.status}</span><span className="diff-path" title={fileLabel(f)}>{fileView==="tree"?(f.originalPath?f.originalPath+" → "+name:name):fileLabel(f)}</span><small>{f.binary?"BIN":f.added!==null?<><span className="good">+{f.added}</span> <span className="danger">−{f.deleted}</span></>:"—"}</small></button>}/>}
      {!rows.length&&<div className="empty-row">{listing?(listing.files.length?"没有匹配的文件":listing.left===listing.right?"两个版本指向同一提交，没有文件差异。":"没有文件差异。"):"请选择版本并比较。"}</div>}</div>
    </div>
    <div className="diff-preview-heading"><strong title={file?fileLabel(file):""}>{file?fileLabel(file):"文件预览"}</strong><div>{preview?.kind==="patch"&&<><button title="上一处差异" onClick={()=>jump(-1)}>↑</button><button title="下一处差异" onClick={()=>jump(1)}>↓</button></>}<button className={!side?"active":""} onClick={()=>setSide(false)}>统一</button><button className={side?"active":""} onClick={()=>setSide(true)}>并排</button></div></div>
    {preview?.message&&<p className="diff-note">{previewMessages[preview.message]??preview.message}</p>}
    {!preview?<div className="empty-row">点击文件查看差异。</div>:preview.kind==="summary"?null:preview.kind==="untracked"?<div className="diff-scroll"><pre>{visual(preview.text)||"(empty file)"}</pre></div>:
      !lines.length?<div className="empty-row">无文本差异（可能只有空白变化）。</div>:
      <div className="diff-scroll" ref={scrollRef} tabIndex={0} aria-label="文件差异">
        {patchTable}
      </div>}
  </div>;
}
export function DiffDetails({listing,file,preview,disabled,copy}:{listing:DiffListing|null;file:DiffFile|null;preview:DiffPreview|null;disabled:boolean;copy:(s:string)=>void}){
  return <div className="version-details"><h2>比较详情</h2>{listing&&<><span className="hint">A / 原版本</span><code className="oid">{listing.left}</code><span className="hint">B / 新版本</span><code className="oid">{listing.right}</code><span>{listing.files.length} 个文件</span></>}{file&&<><strong className="break-anywhere">{fileLabel(file)}</strong><span>{file.status} {file.binary?"· 二进制":""}</span><span>新增 {file.added??"—"} · 删除 {file.deleted??"—"}</span></>}{preview&&preview.kind!=="summary"&&<button disabled={disabled} onClick={()=>copy(preview.text)}>复制{preview.kind==="patch"?" Git patch":"文件内容"}</button>}<p className="hint">只读比较，不切换 HEAD。工作区文件预览读取当前内容；外部修改后请刷新。</p></div>;
}
