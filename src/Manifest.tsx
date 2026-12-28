import {useState} from "react";
import type {VersionManifest} from "./types/git";
import {manifestText} from "./experience";
export function ManifestView({manifest,disabled,onGenerate,onSave,onCopy}:{manifest:VersionManifest|null;disabled:boolean;onGenerate:()=>void;onSave:(format:"json"|"text",content:string)=>void;onCopy:(s:string)=>void}){
  const [format,setFormat]=useState<"json"|"text">("json");
  const [query,setQuery]=useState("");
  const text=manifest?(format==="json"?JSON.stringify(manifest,null,2)+"\n":manifestText(manifest)):"";
  const rows=manifest?.submodules.filter(n=>n.path.toLowerCase().includes(query.toLowerCase()))??[];
  const brief=(s:string|null)=>s?.slice(0,12)??"—";
  return <div className="version-view manifest-view">
    <div className="version-tools"><button className="primary" disabled={disabled} onClick={onGenerate}>{manifest?"重新扫描":"扫描版本清单"}</button><select value={format} onChange={e=>setFormat(e.target.value as "json"|"text")} aria-label="导出格式"><option value="json">JSON</option><option value="text">文本</option></select><button disabled={disabled||!manifest} onClick={()=>onCopy(text)}>复制</button><button disabled={disabled||!manifest} onClick={()=>onSave(format,text)}>保存文件…</button></div>
    {!manifest?<div className="empty-row">扫描当前仓库及所有已知子模块，生成用于工程复现的版本清单。</div>:<>
      <div className="sub-summary"><div><strong>{manifest.submodules.length}</strong><span>子模块</span></div><div><strong>{manifest.submodules.filter(n=>n.initialized).length}</strong><span>已初始化</span></div><div><strong className={manifest.complete?"good":"warning"}>{manifest.complete?"完整":"不完整"}</strong><span>扫描</span></div><div><strong className={manifest.reproducible?"good":"warning"}>{manifest.reproducible?"一致":"需检查"}</strong><span>复现状态</span></div></div>
      <section className="sub-control"><strong>{manifest.repository} · {manifest.rootBranch??"Detached / unborn"}</strong><code className="oid">{manifest.rootOid??"无提交"}</code><span className={manifest.rootDirty?"warning":"good"}>{manifest.rootDirty?"工作区有变化":"工作区干净"} · staged {manifest.stagedFiles} / unstaged {manifest.unstagedFiles} / untracked {manifest.untrackedFiles} / conflicts {manifest.conflicts}</span><p className="hint">扫描时间：{new Date(manifest.capturedAtUnix*1000).toLocaleString()}。清单不包含远端 URL、绝对路径或未提交内容；扫描不是跨仓库原子快照。</p></section>
      <div className="version-tools"><input type="search" data-quick-search placeholder="过滤子模块路径" value={query} onChange={e=>setQuery(e.target.value)}/><span>{rows.length}/{manifest.submodules.length}</span></div>
      <div className="manifest-table-wrap"><table className="manifest-table"><thead><tr><th>子模块</th><th>父 HEAD</th><th>父 Index</th><th>实际 HEAD</th><th>状态</th></tr></thead><tbody>{rows.map(n=><tr key={n.path}><td title={n.path}>{n.path}<small>{n.branch??(n.initialized?"Detached":"未初始化")}</small></td><td title={n.parentHeadOid??""}>{brief(n.parentHeadOid)}</td><td title={n.parentIndexOid??""}>{brief(n.parentIndexOid)}</td><td title={n.actualOid??""}>{brief(n.actualOid)}</td><td className={n.childrenUnknown||n.dirty!==false||n.versionMismatch!==false||n.issueCount||n.conflict?"warning":"good"}>{!n.initialized?"未初始化":n.conflict?"冲突":n.dirty===null?"未知":n.dirty?"有变化":n.versionMismatch?"偏离":"一致"}{n.childrenUnknown?" · 子树未知":""}</td></tr>)}</tbody></table></div>
      <details><summary>预览导出内容</summary><pre className="manifest-preview">{text}</pre></details>
    </>}
  </div>;
}
