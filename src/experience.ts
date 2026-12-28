import type {CommitInfo,VersionManifest} from "./types/git";
export const rtlExtensions=["v","sv","vh","svh","vhd","vhdl","sdc","xdc","tcl","qsf","qpf","xci","ip"];
export type FileScope="all"|"rtl"|"custom";
export function fileMatches(path:string,originalPath:string|null,query:string,scope:FileScope,custom:string):boolean{
  const exts=scope==="rtl"?rtlExtensions:custom.toLowerCase().split(/[\s,;]+/).map(s=>s.replace(/^\./,"")).filter(Boolean);
  const q=query.trim().toLowerCase();
  return [path,originalPath].some(p=>{
    if(p===null)return false;
    const name=p.toLowerCase();
    return name.includes(q)&&(scope==="all"||exts.some(ext=>name.endsWith("."+ext)));
  });
}
export type GraphRow={column:number;incoming:boolean;edges:{from:number;to:number;parent:boolean}[];width:number};
export function graphRows(commits:CommitInfo[]):GraphRow[]{
  let lanes:string[]=[];
  return commits.map(c=>{
    const before=[...lanes];
    const incoming=before.includes(c.oid);
    const column=incoming?before.indexOf(c.oid):before.length;
    const after=before.filter(id=>id!==c.oid);
    let insert=Math.min(column,after.length);
    for(const p of c.parents)if(!after.includes(p)){after.splice(insert++,0,p);}
    const edges=before.flatMap((id,from)=>id===c.oid?[]:[{from,to:after.indexOf(id),parent:false}]);
    for(const p of c.parents)edges.push({from:column,to:after.indexOf(p),parent:true});
    lanes=after;
    return {column,incoming,edges,width:Math.max(column+1,before.length,after.length)};
  });
}
export function manifestText(m:VersionManifest):string {
  const val=(v:unknown)=>v===null?"unknown":String(v);
  const fields=(obj:Record<string,unknown>)=>Object.entries(obj).map(([k,v])=>k+": "+val(v)).join("\n");
  const {submodules,...root}=m;
  return "GitNest version manifest\n"+fields(root)+"\n\n"+submodules.map(n=>fields({...n})).join("\n\n")+"\n";
}
