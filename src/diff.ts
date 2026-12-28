export type PatchLine = {kind:"meta"|"context"|"add"|"delete"; text:string; old:number|null; next:number|null};
export function parsePatch(patch:string):PatchLine[] {
  const lines=patch.split("\n");
  if(lines.at(-1)==="")lines.pop();
  let old=0,next=0,oldRemaining=0,nextRemaining=0;
  return lines.map(text=>{
    const hunk=/^@@ -(\d+)(?:,(\d+))? \+(\d+)(?:,(\d+))? @@/.exec(text);
    if(hunk){old=Number(hunk[1]);next=Number(hunk[3]);oldRemaining=Number(hunk[2]??1);nextRemaining=Number(hunk[4]??1);}
    else if(oldRemaining||nextRemaining){
      if(text.startsWith("-")&&oldRemaining){oldRemaining--;return {kind:"delete",text:text.slice(1),old:old++,next:null};}
      if(text.startsWith("+")&&nextRemaining){nextRemaining--;return {kind:"add",text:text.slice(1),old:null,next:next++};}
      if(text.startsWith(" ")&&oldRemaining&&nextRemaining){oldRemaining--;nextRemaining--;return {kind:"context",text:text.slice(1),old:old++,next:next++};}
    }
    return {kind:"meta",text,old:null,next:null};
  });
}
export type Pair = {left:PatchLine|null;right:PatchLine|null;meta?:string};
export function pairPatch(lines:PatchLine[]):Pair[] {
  const result:Pair[]=[];
  for(let i=0;i<lines.length;){
    const line=lines[i];
    if(line.kind==="meta"){result.push({left:null,right:null,meta:line.text});i++;continue;}
    if(line.kind==="context"){result.push({left:line,right:line});i++;continue;}
    const removed:PatchLine[]=[],added:PatchLine[]=[];
    while(i<lines.length&&(lines[i].kind==="add"||lines[i].kind==="delete")){
      const row=lines[i++];(row.kind==="add"?added:removed).push(row);
    }
    for(let j=0;j<Math.max(removed.length,added.length);j++)result.push({left:removed[j]??null,right:added[j]??null});
  }
  return result;
}
