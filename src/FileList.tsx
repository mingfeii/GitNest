import {useEffect,useMemo,useRef,useState} from "react";
import type {ReactNode} from "react";
import {buildFileTree,folderFiles,parentFolders,visibleFileRows} from "./fileTree";
import type {FileEntry,FileTreeNode} from "./fileTree";

export type FileViewMode="tree"|"flat";
export function useFileViewMode(){
  const [mode,setMode]=useState<FileViewMode>(()=>{try{return localStorage.getItem("gitnest-file-view")==="flat"?"flat":"tree";}catch{return "tree";}});
  function change(next:FileViewMode){setMode(next);try{localStorage.setItem("gitnest-file-view",next);}catch{}}
  return [mode,change] as const;
}
export function FileViewToggle({mode,onChange}:{mode:FileViewMode;onChange:(mode:FileViewMode)=>void}){
  return <div className="file-view-toggle" aria-label="文件显示方式"><button className={"small "+(mode==="tree"?"active":"")} aria-pressed={mode==="tree"} onClick={()=>onChange("tree")}>目录树</button><button className={"small "+(mode==="flat"?"active":"")} aria-pressed={mode==="flat"} onClick={()=>onChange("flat")}>平铺</button></div>;
}
function FolderCheckbox({paths,selected,disabled,onToggle,name}:{paths:string[];selected:Set<string>;disabled:boolean;onToggle:(paths:string[],checked:boolean)=>void;name:string}){
  const count=paths.reduce((sum,p)=>sum+(selected.has(p)?1:0),0);
  const ref=useRef<HTMLInputElement>(null);
  useEffect(()=>{if(ref.current)ref.current.indeterminate=count>0&&count<paths.length;},[count,paths.length]);
  return <input ref={ref} type="checkbox" aria-label={"选择目录 "+name} title="选择此目录中所有匹配文件，包括折叠的文件" checked={count===paths.length} disabled={disabled} onChange={e=>onToggle(paths,e.target.checked)}/>;
}
const PAGE=250;
export function FileList<T extends FileEntry>({entries,mode,searching=false,revealPath,renderFile,getKey,selected,onToggleFolder,disabled=false}:{
  entries:T[]; mode:FileViewMode; searching?:boolean; revealPath?:string; renderFile:(entry:T,name:string,depth:number)=>ReactNode; getKey?:(entry:T)=>string;
  selected?:Set<string>; onToggleFolder?:(paths:string[],checked:boolean)=>void; disabled?:boolean;
}){
  const [allOpen,setAllOpen]=useState(false);
  const [overrides,setOverrides]=useState<Map<string,boolean>>(new Map());
  const [limit,setLimit]=useState(PAGE);
  const tree=useMemo(()=>buildFileTree(entries),[entries]);
  useEffect(()=>{setOverrides(new Map());setLimit(PAGE);},[searching]);
  useEffect(()=>{if(revealPath)setOverrides(old=>{const next=new Map(old);parentFolders(revealPath).forEach(p=>next.set(p,true));return next;});},[revealPath]);
  const defaultOpen=allOpen||searching;
  const isOpen=(path:string)=>overrides.get(path)??defaultOpen;
  const rows=useMemo(()=>mode==="tree"?visibleFileRows(tree,p=>overrides.get(p)??defaultOpen):entries.map(entry=>({node:{kind:"file",name:entry.path,path:entry.path,entry} as FileTreeNode<T>,depth:0})),[tree,entries,mode,overrides,defaultOpen]);

  const visibleLimit=limit;
  function setOpen(open:boolean){setAllOpen(open);setOverrides(new Map());if(!open&&searching){const next=new Map<string,boolean>();function visit(nodes:FileTreeNode<T>[]){for(const node of nodes)if(node.kind==="folder"){next.set(node.path,false);visit(node.children);}}visit(tree);setOverrides(next);}setLimit(PAGE);}
  return <>
    {mode==="tree"&&tree.some(n=>n.kind==="folder")&&<div className="file-tree-tools"><button className="small" onClick={()=>setOpen(true)}>展开全部</button><button className="small" onClick={()=>setOpen(false)}>折叠全部</button></div>}
    {rows.slice(0,visibleLimit).map(({node,depth})=>node.kind==="folder"?<div className="file-folder" key={"d:"+node.path} style={{paddingLeft:8+Math.min(depth,16)*16}}>
      <button className="file-folder-toggle" aria-expanded={isOpen(node.path)} title={node.path} onClick={()=>setOverrides(old=>{const next=new Map(old);next.set(node.path,!isOpen(node.path));return next;})}><span aria-hidden="true" className="folder-caret">{isOpen(node.path)?"▾":"▸"}</span><span className="folder-icon" aria-hidden="true"/><strong>{node.name}</strong><span className="muted">{node.count}</span></button>
      {selected&&onToggleFolder&&<FolderCheckbox paths={folderFiles(node).map(f=>f.path)} selected={selected} disabled={disabled} onToggle={onToggleFolder} name={node.path}/>}
    </div>:<div key={"f:"+(getKey?.(node.entry)??node.path)} className="file-tree-leaf" style={{paddingLeft:mode==="tree"?Math.min(depth,16)*16:0}}>{renderFile(node.entry,node.name,depth)}</div>)}
    {rows.length>visibleLimit&&<button className="file-load-more" onClick={()=>setLimit(visibleLimit+PAGE)}>显示更多（剩余 {rows.length-visibleLimit} 行）</button>}
  </>;
}
