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
