/** Cached snapshots are deliberately scoped to registered checkout paths, not URLs. */
export function normalizedRepoPath(path:string):string {
  const windows=/^(?:[a-z]:[\\/]|[\\/]{2})/i.test(path);
  let p=windows?path.replace(/\\/g,"/"):path;
  if(p.toUpperCase().startsWith("//?/UNC/"))p="//"+p.slice(8);
  else if(p.startsWith("//?/"))p=p.slice(4);
  p=p.replace(/\/+$/,"");
  return windows?p.toLowerCase():p;
}
export function isRepoAncestor(parent:string,child:string):boolean {
  const p=normalizedRepoPath(parent),c=normalizedRepoPath(child);
  return !!p&&p!==c&&c.startsWith(p+"/");
}
export function relatedRepoPaths(a:string,b:string):boolean {
  return normalizedRepoPath(a)===normalizedRepoPath(b)||isRepoAncestor(a,b)||isRepoAncestor(b,a);
}
export function nearestRegisteredParent<T extends {id:string;path:string}>(repos:T[],child:T):T|undefined {
  return repos.filter(r=>r.id!==child.id&&isRepoAncestor(r.path,child.path))
    .sort((a,b)=>normalizedRepoPath(b.path).length-normalizedRepoPath(a.path).length)[0];
}
export type CacheEntry<T>={session:T;path:string;stale:boolean};
export class WorkspaceCache<T>{
  private readonly entries=new Map<string,CacheEntry<T>>();
  get(id:string){return this.entries.get(id);}
  save(id:string,path:string,session:T,stale=false){this.entries.set(id,{session,path,stale});}
  prune(ids:Iterable<string>){const keep=new Set(ids);for(const id of this.entries.keys())if(!keep.has(id))this.entries.delete(id);}
  invalidateRelated(path:string,exceptId?:string){
    for(const [id,entry] of this.entries)if(id!==exceptId&&relatedRepoPaths(entry.path,path))entry.stale=true;
  }
}
