import type {FileScope} from "./experience";
export function FileFilter({query,scope,custom,onChange,count,total}:{query:string;scope:FileScope;custom:string;onChange:(q:string,s:FileScope,c:string)=>void;count:number;total:number}){
  return <div className="file-filter">
    <input type="search" data-quick-search aria-label="搜索文件" placeholder="过滤路径… (Ctrl+P)" value={query} onChange={e=>onChange(e.target.value,scope,custom)}/>
    <select aria-label="文件类型" value={scope} onChange={e=>onChange(query,e.target.value as FileScope,custom)}><option value="all">全部文件</option><option value="rtl">RTL / FPGA</option><option value="custom">自定义后缀</option></select>
    {scope==="custom"&&<input placeholder=".sv, .vhd, .tcl" aria-label="自定义后缀" value={custom} onChange={e=>onChange(query,scope,e.target.value)}/>}
    <span className="muted">{count}/{total}</span>
  </div>;
}
