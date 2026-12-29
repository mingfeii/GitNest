export type FileEntry = {path:string};
export type FileTreeNode<T extends FileEntry> =
  | {kind:"folder"; name:string; path:string; count:number; children:FileTreeNode<T>[]}
  | {kind:"file"; name:string; path:string; entry:T};

type Folder<T extends FileEntry> = {name:string; path:string; count:number; folders:Map<string,Folder<T>>; files:FileTreeNode<T>[]};

// Git uses forward slashes even on Windows. Do not normalize case or backslashes:
// a Git pathname is an exact identifier, not a filesystem lookup.
export function buildFileTree<T extends FileEntry>(entries:readonly T[]):FileTreeNode<T>[] {
  const folder=(name:string,path:string):Folder<T>=>({name,path,count:0,folders:new Map(),files:[]});
  const root=folder("","");
  for(const entry of entries){
    const parts=entry.path.split("/");
    let parent=root;
    for(const part of parts.slice(0,-1)){
      const path=parent.path?parent.path+"/"+part:part;
      if(!parent.folders.has(part))parent.folders.set(part,folder(part,path));
      parent=parent.folders.get(part)!;
      parent.count++;
    }
    parent.files.push({kind:"file",name:parts.at(-1)??entry.path,path:entry.path,entry});
  }
  const sorted=(a:{name:string},b:{name:string})=>a.name.localeCompare(b.name);
  function finish(node:Folder<T>):FileTreeNode<T>[] {
    return [...Array.from(node.folders.values()).sort(sorted).map(f=>({kind:"folder" as const,name:f.name,path:f.path,count:f.count,children:finish(f)})),...node.files.sort(sorted)];
  }
  return finish(root);
}
export function folderFiles<T extends FileEntry>(node:FileTreeNode<T>):T[] {
  return node.kind==="file"?[node.entry]:node.children.flatMap(folderFiles);
}
export function parentFolders(path:string):string[]{
  const parts=path.split("/");
  return parts.slice(0,-1).map((_,i)=>parts.slice(0,i+1).join("/"));
}
export function visibleFileRows<T extends FileEntry>(tree:FileTreeNode<T>[],isOpen:(path:string)=>boolean,depth=0):{node:FileTreeNode<T>;depth:number}[]{
  return tree.flatMap(node=>[{node,depth},...(node.kind==="folder"&&isOpen(node.path)?visibleFileRows(node.children,isOpen,depth+1):[])]);
}
