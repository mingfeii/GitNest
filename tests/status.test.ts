import test from "node:test";
import assert from "node:assert/strict";
import { staged, unstaged, fuzzyMatch, flattenSubmodules, type SubmoduleNode, type Change } from "../src/types/git.ts";
const base: Change = { path: "rtl/a.sv", originalPath: null, index: ".", worktree: ".", conflict: false, untracked: false, submodule: false };
test("stage and worktree are independent", () => {
  const c = {...base, index: "M", worktree: "M"};
  assert.equal(staged(c), true);
  assert.equal(unstaged(c), true);
  assert.equal(unstaged({...c,worktree:"."}), false);
});
test("untracked and conflict flags override index classification", () => {
  assert.equal(staged({...base,untracked:true}), false);
  assert.equal(unstaged({...base,untracked:true}), true);
  const conflict = {...base,index:"U",worktree:"U",conflict:true};
  assert.equal(staged(conflict), false);
  assert.equal(unstaged(conflict), false);
});
test("rename and submodule rows preserve normal stage classification", () => {
  assert.equal(staged({...base,index:"R",originalPath:"old.sv"}), true);
  assert.equal(unstaged({...base,submodule:true,worktree:"M"}), true);
});

test("branch search handles case, substrings and fuzzy subsequences", () => {
  assert.equal(fuzzyMatch("feature/RTL-pipeline", "rtl"), true);
  assert.equal(fuzzyMatch("origin/develop", "ordev"), true);
  assert.equal(fuzzyMatch("feature/RTL", "xyz"), false);
  assert.equal(fuzzyMatch("main", ""), true);
});

test("nested submodule tree retains root-relative keys and order", () => {
    const node=(key:string,children:SubmoduleNode[]=[]):SubmoduleNode=>({key,path:key.split("/").at(-1)!,diskPath:key,declaredName:null,declaredUrl:null,configuredUrl:null,fetchUrls:[],headOid:null,indexOid:null,actualOid:null,branch:null,initialized:false,missing:true,dirty:null,localDirty:null,gitlinkChanged:false,versionMismatch:null,conflict:false,childrenUnknown:true,issues:[],descendantIssues:0,children});
    assert.deepEqual(flattenSubmodules([node("a",[node("a/b")]),node("c")]).map(n=>n.key),["a","a/b","c"]);
});

import {parsePatch,pairPatch} from "../src/diff.ts";
test("unified hunks preserve line numbers, blank lines, whitespace, and metadata",()=>{
  const rows=parsePatch("diff --git a/a.sv b/a.sv\n@@ -3,3 +8,4 @@\n unchanged\n- old\n+  new\n+\n end\n\\ No newline at end of file\n");
  assert.deepEqual(rows.slice(2,7).map(r=>[r.kind,r.old,r.next,r.text]),[
    ["context",3,8,"unchanged"],["delete",4,null," old"],["add",null,9,"  new"],["add",null,10,""],["context",5,11,"end"]
  ]);
  const pairs=pairPatch(rows);
  assert.equal(pairs[3].left?.text," old");assert.equal(pairs[3].right?.text,"  new");
  assert.equal(pairs[4].left,null);assert.equal(pairs[4].right?.text,"");
  assert.equal(pairs.at(-1)?.meta,"\\ No newline at end of file");
});
test("patch metadata is not mistaken for additions or deletions",()=>{
  const rows=parsePatch("--- a/name\n+++ b/name\n@@ -0,0 +1 @@\n+++literal\n");
  assert.deepEqual(rows.map(r=>r.kind),["meta","meta","meta","add"]);
  assert.equal(rows.at(-1)?.text,"++literal");
});

import {fileMatches,graphRows,manifestText} from "../src/experience.ts";
test("RTL and custom filters match renamed paths case-insensitively",()=>{
  assert.equal(fileMatches("rtl/top.SV",null,"TOP","rtl",""),true);
  assert.equal(fileMatches("new.txt","old.SVH","old","rtl",""),true);
  assert.equal(fileMatches("rtl/readme.md",null,"","rtl",""),false);
  assert.equal(fileMatches("constraints/design.XDC",null,"","custom",".xdc, .sv"),true);
  assert.equal(fileMatches("foo.sv",null,"","custom",""),false);
});
test("graph lanes represent real merge parents and preserve unresolved edges",()=>{
  const c=(oid:string,parents:string[])=>({oid,parents,author:"",date:"",subject:"",decorations:""});
  const rows=graphRows([c("merge",["a","b"]),c("a",["base"]),c("b",["base"]),c("base",[])]);
  assert.equal(rows[0].edges.length,2);
  assert.deepEqual(rows[0].edges.map(e=>e.to),[0,1]);
  assert.equal(rows[1].incoming,true);
  assert.equal(rows[2].incoming,true);
  assert.equal(rows[3].incoming,true);
  assert.equal(rows[3].edges.length,0);
});
test("manifest text preserves unknown instead of converting to clean",()=>{
  const m={schemaVersion:1,capturedAtUnix:0,repository:"fpga",rootOid:null,rootBranch:null,rootDirty:false,stagedFiles:0,unstagedFiles:0,untrackedFiles:0,conflicts:0,complete:false,reproducible:false,blockerCount:0,warningCount:0,submodules:[]};
  const text=manifestText(m);
  assert.match(text,/rootOid: unknown/);
  assert.match(text,/reproducible: false/);
});

import {branchComparison,branchEndpoint,headEndpoint,comparisonRequest,type BranchInfo} from "../src/types/git.ts";
const branch=(name:string,reference:string,oid="a".repeat(40)):BranchInfo=>({name,reference,oid,remote:reference.startsWith("refs/remotes/"),current:false,upstream:null,tracking:null,pointsAtHead:false,containsHead:false,reflogSource:false,suggestedLocal:null});
test("branch comparison keeps chosen baseline, target order and full refs",()=>{
  const a=branch("main","refs/heads/main"), b=branch("origin/main","refs/remotes/origin/main"), c=branch("feature/rtl","refs/heads/feature/rtl");
  const plan=branchComparison([a,b,c],[b.reference,c.reference,a.reference])!;
  assert.deepEqual(plan.base,branchEndpoint(b));
  assert.deepEqual(plan.targets,[branchEndpoint(c),branchEndpoint(a)]);
  assert.deepEqual(comparisonRequest(plan,1,true),{mode:"compare",left:b.reference,right:a.reference,parent:0,ignoreWhitespace:true});
});
test("branch selection drops removed/duplicate refs but keeps refs sharing an OID",()=>{
  const a=branch("main","refs/heads/main"), b=branch("origin/main","refs/remotes/origin/main");
  assert.equal(branchComparison([a,b],["refs/heads/deleted",a.reference,a.reference]),null);
  const plan=branchComparison([a,b],[a.reference,a.reference,b.reference])!;
  assert.equal(plan.targets.length,1);
  assert.equal(plan.targets[0].revision,b.reference);
});
test("detached comparison pins exact HEAD as A and uses candidate ref as B",()=>{
  const oid="ab".repeat(20), b=branch("origin/rtl","refs/remotes/origin/rtl",oid);
  const request=comparisonRequest({base:headEndpoint(oid),targets:[branchEndpoint(b)]},0);
  assert.equal(request.left,oid);
  assert.equal(request.right,b.reference);
  assert.equal(request.mode,"compare");
});

import {buildFileTree,folderFiles,parentFolders,visibleFileRows} from "../src/fileTree.ts";
test("file tree groups actual Git paths with recursive counts and preserves exact entries",()=>{
  const entries=[{path:"rtl/core/a.sv",status:"M"},{path:"rtl/core/b.sv",status:"A"},{path:"rtl/top.sv",status:"D"},{path:"README.md",status:"M"},{path:"constraints/top.xdc",status:"M"}];
  const tree=buildFileTree(entries);
  const rtl=tree.find(n=>n.path==="rtl")!;
  assert.equal(rtl.kind,"folder");if(rtl.kind!=="folder")throw new Error("expected folder");
  assert.equal(rtl.count,3);
  assert.deepEqual(folderFiles(rtl).map(f=>f.path),["rtl/core/a.sv","rtl/core/b.sv","rtl/top.sv"]);
  assert.equal(folderFiles(rtl)[0],entries[0]);
  assert.deepEqual(parentFolders("rtl/core/a.sv"),["rtl","rtl/core"]);
});
test("collapsed directories hide descendants only; filtered trees never include nonmatching files",()=>{
  const tree=buildFileTree([{path:"rtl/core/a.sv"},{path:"rtl/core/b.sv"},{path:"rtl/top.sv"},{path:"README.md"}]);
  assert.deepEqual(visibleFileRows(tree,()=>false).map(r=>r.node.path),["rtl","README.md"]);
  const open=visibleFileRows(tree,p=>p==="rtl");
  assert.deepEqual(open.map(r=>[r.node.path,r.depth]),[["rtl",0],["rtl/core",1],["rtl/top.sv",1],["README.md",0]]);
  const filtered=buildFileTree([{path:"rtl/core/b.sv"}]);
  assert.deepEqual(folderFiles(filtered[0]).map(f=>f.path),["rtl/core/b.sv"]);
});
test("tree handles case-sensitive directories, same basenames and renamed file identity",()=>{
  const renamed={path:"RTL/a.sv",originalPath:"old/a.sv"};
  const entries=[renamed,{path:"rtl/a.sv",originalPath:null},{path:"rtl/submodule",originalPath:null},{path:"back\\slash.sv",originalPath:null}];
  const tree=buildFileTree(entries);
  assert.equal(tree.filter(n=>n.kind==="folder").length,2);
  assert.equal(folderFiles(tree.find(n=>n.path==="RTL")!)[0],renamed);
  assert.equal(tree.find(n=>n.path==="back\\slash.sv")?.kind,"file");
  assert.equal(visibleFileRows(tree,()=>true).filter(r=>r.node.kind==="file").length,4);
});

import {WorkspaceCache,nearestRegisteredParent,relatedRepoPaths,normalizedRepoPath,isRepoAncestor} from "../src/workspaceCache.ts";
test("workspace cache preserves independent repo sessions without re-reading other checkouts",()=>{
  const cache=new WorkspaceCache<{tab:string;draft:string;loadedPages:string[]}>();
  const parent={tab:"submodules",draft:"parent draft",loadedPages:["submodules","branches"]};
  const child={tab:"diff",draft:"child draft",loadedPages:["diff","history"]};
  cache.save("a","C:\\work\\camera",parent);
  cache.save("b","C:\\work\\camera\\lib\\rtl",child);
  assert.equal(cache.get("a")?.session,parent);assert.equal(cache.get("b")?.session,child);
  assert.equal(cache.get("a")?.stale,false);assert.equal(cache.get("b")?.stale,false);
  cache.invalidateRelated("C:\\work\\camera\\lib\\rtl","b");
  assert.equal(cache.get("a")?.stale,true);assert.equal(cache.get("b")?.stale,false);
  assert.equal(cache.get("a")?.session.draft,"parent draft");
  cache.save("a","C:\\work\\camera",parent);
  assert.equal(cache.get("a")?.stale,false);
  cache.prune(["b"]);assert.equal(cache.get("a"),undefined);assert.equal(cache.get("b")?.session,child);
});
test("related repository invalidation handles nested checkouts without touching siblings or prefix matches",()=>{
  const c=new WorkspaceCache<string>();
  c.save("parent","C:/fpga/main","parent");c.save("child","C:/fpga/main/lib/rtl","child");
  c.save("nested","C:/fpga/main/lib/rtl/vendor","nested");c.save("sibling","C:/fpga/main/lib/other","sibling");c.save("prefix","C:/fpga/main_backup","backup");
  c.invalidateRelated("c:\\FPGA\\main\\lib\\rtl","child");
  assert.equal(c.get("parent")?.stale,true);assert.equal(c.get("nested")?.stale,true);
  assert.equal(c.get("child")?.stale,false);assert.equal(c.get("sibling")?.stale,false);assert.equal(c.get("prefix")?.stale,false);
  assert.equal(relatedRepoPaths("C:/fpga/main_backup","C:/fpga/main"),false);
});
test("return parent finds the nearest registered ancestor and normalizes canonical Windows paths",()=>{
  const repos=[{id:"root",path:"F:/work/project"},{id:"mid",path:"F:\\work\\project\\lib\\mid"},{id:"leaf",path:"\\\\?\\F:\\work\\project\\lib\\mid\\ip\\leaf"},{id:"other",path:"F:/work/project2"}];
  assert.equal(nearestRegisteredParent(repos,repos[2])?.id,"mid");
  assert.equal(nearestRegisteredParent(repos,repos[0]),undefined);
  assert.equal(normalizedRepoPath("\\\\?\\UNC\\SERVER\\Share\\Project"),"//server/share/project");
  assert.equal(isRepoAncestor("F:/work/project","F:/work/project2"),false);
  assert.equal(isRepoAncestor("/home/A","/home/a/repo"),false);
});
