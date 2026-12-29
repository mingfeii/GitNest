import type {BranchInfo,BranchListing,CommitInfo,ComparisonPlan,DetachedTarget,DiffFile,DiffListing,DiffPreview,DiffRequest,Status,SubmoduleTree,VersionManifest} from "./types/git";
import {defaultDiff} from "./types/git";
import type {FileScope} from "./experience";
export type WorkspaceTab="changes"|"branches"|"history"|"submodules"|"diff"|"manifest";
export interface RepoSession{
  tab:WorkspaceTab; status:Status|null; remote:string; lastRefresh:string|null; message:string;
  detachedTargets:DetachedTarget[]|null;detachedRef:string;lastPublished:{oid:string;remote:string;destination:string}|null;
  selectedStaged:string[];selectedWork:string[];selectedUntracked:string[];
  branchListing:BranchListing|null;branchPreview:BranchInfo|null;branchSelection:string[];comparison:ComparisonPlan|null;
  commits:CommitInfo[];nextOffset:number|null;commitPreview:CommitInfo|null;
  subTree:SubmoduleTree|null;selectedSub:string|null;
  diffRequest:DiffRequest;diffListing:DiffListing|null;diffFile:DiffFile|null;diffPreview:DiffPreview|null;
  manifest:VersionManifest|null;fileQuery:string;fileScope:FileScope;customSuffix:string;
  loadedPages:string[];
}
export function emptyRepoSession():RepoSession{
  return {tab:"changes",status:null,remote:"",lastRefresh:null,message:"",detachedTargets:null,detachedRef:"",lastPublished:null,
    selectedStaged:[],selectedWork:[],selectedUntracked:[],branchListing:null,branchPreview:null,branchSelection:[],comparison:null,
    commits:[],nextOffset:null,commitPreview:null,subTree:null,selectedSub:null,diffRequest:defaultDiff(),diffListing:null,diffFile:null,diffPreview:null,
    manifest:null,fileQuery:"",fileScope:"all",customSuffix:"",loadedPages:[]};
}
