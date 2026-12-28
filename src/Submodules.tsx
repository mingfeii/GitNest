import { useState } from "react";
import { flattenSubmodules } from "./types/git";
import type { SubmoduleAction, SubmoduleNode, SubmodulePlan, SubmoduleReport, SubmoduleRequest, SubmoduleTree } from "./types/git";
const brief=(oid:string|null)=>oid?.slice(0,12)??"—";
export const actionName=(action:SubmoduleAction)=>action==="update"?"恢复记录版本":action==="sync"?"同步 URL":"初始化配置";
function StatusTags({n}:{n:SubmoduleNode}) {
  return <div className="sub-tags">
    {!n.initialized&&<span className="sub-tag warn">{n.missing?"目录缺失":"未初始化"}</span>}
    {n.initialized&&n.versionMismatch===false&&!n.localDirty&&!n.issues.length&&<span className="sub-tag ok">版本一致</span>}
    {n.versionMismatch&&<span className="sub-tag warn">版本偏离</span>}
    {n.gitlinkChanged&&<span className="sub-tag">Index 已变更</span>}
    {n.localDirty&&<span className="sub-tag bad">本地修改</span>}
    {n.conflict&&<span className="sub-tag bad">冲突</span>}
    {n.issues.length>0&&<span className="sub-tag bad">异常 {n.issues.length}</span>}
    {n.descendantIssues>0&&<span className="sub-tag warn">后代异常 {n.descendantIssues}</span>}
    {n.childrenUnknown&&<span className="sub-tag">子树未知</span>}
  </div>;
}
function Actions({keyValue,disabled,onPlan}:{keyValue:string|null;disabled:boolean;onPlan:(r:SubmoduleRequest)=>void}){
  const [recursive,setRecursive]=useState(true);
  return <div className="sub-actions">
    <label className="recursive-choice"><input type="checkbox" checked={recursive} disabled={disabled} onChange={e=>setRecursive(e.target.checked)}/>包含后代</label>
    <div className="sub-action-buttons">
      <button disabled={disabled} onClick={()=>onPlan({action:"init",key:keyValue,recursive})}>Init</button>
      <button disabled={disabled} onClick={()=>onPlan({action:"sync",key:keyValue,recursive})}>Sync URL</button>
      <button className="primary" disabled={disabled} onClick={()=>onPlan({action:"update",key:keyValue,recursive})}>恢复记录版本</button>
    </div>
  </div>;
}
export function SubmodulesView({tree,selected,onSelect,onPlan,plan,report,disabled}:{tree:SubmoduleTree|null;selected:string|null;onSelect:(key:string)=>void;onPlan:(r:SubmoduleRequest)=>void;plan:SubmodulePlan|null;report:SubmoduleReport|null;disabled:boolean}){
  const [collapsed,setCollapsed]=useState<Set<string>>(new Set());
  const nodes=tree?.nodes??[];
  const all=flattenSubmodules(nodes);
  const toggle=(key:string)=>setCollapsed(old=>{const next=new Set(old);if(next.has(key))next.delete(key);else next.add(key);return next;});
  function render(n:SubmoduleNode,depth:number){
    return <div key={n.key}>
      <div className={"sub-row "+(selected===n.key?"selected":"")} style={{paddingLeft:12+depth*18}}>
        <button className="tree-toggle" disabled={!n.children.length||disabled} title={collapsed.has(n.key)?"展开":"折叠"} onClick={()=>toggle(n.key)}>{n.children.length?(collapsed.has(n.key)?"▸":"▾"):"·"}</button>
        <button className="sub-node-select" disabled={disabled} onClick={()=>onSelect(n.key)}>
          <div className="sub-node-name"><strong title={n.key}>{n.path}</strong><span className="muted">{n.initialized?(n.branch??"Detached HEAD"):"—"}</span></div>
          <StatusTags n={n}/>
          <div className="sub-oids"><span title={n.headOid??""}>HEAD <code>{brief(n.headOid)}</code></span><span title={n.indexOid??""}>Index <code>{brief(n.indexOid)}</code></span><span title={n.actualOid??""}>Actual <code>{brief(n.actualOid)}</code></span></div>
        </button>
      </div>
      {!collapsed.has(n.key)&&n.children.map(c=>render(c,depth+1))}
    </div>;
  }
  return <div className="version-view sub-view">
    <div className="sub-summary"><div><strong>{all.length}</strong><span>已发现节点</span></div><div><strong>{all.filter(n=>n.initialized).length}</strong><span>已初始化</span></div><div><strong className="warning">{all.filter(n=>n.versionMismatch).length}</strong><span>版本偏离</span></div><div><strong className="warning">{all.filter(n=>n.childrenUnknown).length}</strong><span>未知子树</span></div></div>
    <section className="sub-control"><div className="sub-control-title"><strong>整个仓库</strong><span className="hint">以父仓库 Index gitlink 为目标</span></div><Actions keyValue={null} disabled={disabled||!tree||!all.length} onPlan={onPlan}/></section>
    {tree?.blockers.map((b,i)=><div className="sub-alert bad" key={i}>{b}</div>)}
    {plan&&plan.blockers.length>0&&<section className="sub-result"><h3 className="danger">预检阻止操作</h3>{plan.blockers.map((b,i)=><p key={i}>{b}</p>)}<span className="hint">未执行 Git 写入操作。</span></section>}
    {report&&<section className="sub-result"><h3 className={report.success?"good":"danger"}>{report.success?"操作完成并验证":"操作失败或未完全完成"}</h3>{report.error&&<p className="danger">{report.error}</p>}{report.steps.map((step,i)=><div className="sub-step" key={i}><span className={step.ok?"good":"danger"}>{step.ok?"OK":"FAIL"}</span><span>{step.key}</span><small>{step.message}</small></div>)}{!report.success&&<p className="hint">操作非原子，部分节点可能已改变；请检查刷新后的状态，不会自动回滚。</p>}</section>}
    <div className="version-list sub-tree">{!tree?<div className="empty-row">正在读取 Submodule 树，或请刷新重试。</div>:!nodes.length?<div className="empty-row">没有发现 Submodule 声明或 gitlink。</div>:nodes.map(n=>render(n,0))}</div>
  </div>;
}
export function SubmoduleDetails({node,disabled,onPlan,copy,openRepo,compare,upgrade}:{node:SubmoduleNode|null;disabled:boolean;onPlan:(r:SubmoduleRequest)=>void;copy:(s:string)=>void;openRepo:(key:string)=>void;compare:(key:string,left:string,right:string)=>void;upgrade:(key:string)=>void}){
  return <div className="commit-panel sub-details">
    <h2>Submodule 详情</h2>
    {!node?<p className="hint">点击树中的节点查看父 HEAD、Index 和子模块实际 HEAD，或针对单个节点进行操作。</p>:<>
      <strong className="break-anywhere">{node.key}</strong><StatusTags n={node}/>
      <span className="hint">磁盘路径</span><code className="oid">{node.diskPath}</code><button disabled={disabled} onClick={()=>copy(node.diskPath)}>复制路径</button><button disabled={disabled||!node.initialized} onClick={()=>openRepo(node.key)}>作为仓库打开</button><button disabled={disabled||!node.initialized||!node.actualOid||!node.indexOid} onClick={()=>compare(node.key,node.indexOid!,node.actualOid!)}>比较父 Index → 实际 HEAD</button><button disabled={disabled||!node.initialized||node.dirty!==false||node.conflict} onClick={()=>upgrade(node.key)}>升级至已 Fetch 远端版本…</button><span className="hint">高级：先在子仓库 Fetch，再预览跟踪分支的指定 OID；不递归或自动提交。</span>
      {([["父 HEAD 记录",node.headOid],["父 Index 目标",node.indexOid],["实际 HEAD",node.actualOid]] as const).map(([label,oid])=><div className="sub-oid-detail" key={label}><span className="hint">{label}</span><code className="oid">{oid??"未知 / 不存在"}</code>{oid&&<button className="small" disabled={disabled} onClick={()=>copy(oid)}>复制</button>}</div>)}
      <span className="hint">分支：{node.initialized?(node.branch??"Detached HEAD"):"未初始化"}</span>
      <span className="hint">工作区：{node.dirty===null?"未知":node.dirty?"状态有变化":"干净"}{node.localDirty?"（存在真实本地修改）":""}</span>
      <span className="hint">声明 URL</span><code className="oid">{node.declaredUrl??"未知"}</code>
      <span className="hint">父仓库配置 URL</span><code className="oid">{node.configuredUrl??"尚未登记"}</code><span className="hint">子模块本地 Fetch 远端</span>{node.fetchUrls.length?node.fetchUrls.map((u,i)=><code className="oid" key={i}>{u}</code>):<code className="oid">未配置 / 未初始化</code>}
      {node.issues.map((i,k)=><p className="danger" key={k}>{i}</p>)}
      <Actions keyValue={node.key} disabled={disabled} onPlan={onPlan}/>
      <p className="hint">恢复使用 Index 记录的版本，不会追踪远端最新分支，也不会自动提交。</p>
    </>}
  </div>;
}
