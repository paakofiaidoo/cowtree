(()=>{const c=__CONFIG__;let used=false;const timers={};
const post=d=>fetch(c.url,{method:'POST',mode:'no-cors',body:JSON.stringify({version:c.version,at:Date.now(),...d})}).catch(()=>{});
const full={};let named=false;
window.cowtree={note:({screen,name,status=null,note=''}={})=>{if(!screen)return;named=true;const n=String(name||screen).slice(0,120),d={sid:String(screen),screen:n,status,note:String(note).slice(0,20000)};
if(parent!==window)parent.postMessage({cowtreeScreen:d},'*');
if(used&&(status||note||full[n])){full[n]=!!(status||note);later('m'+n,d)}},submit:()=>{if(parent!==window)parent.postMessage({cowtreeSubmit:true},'*')}};
addEventListener('message',e=>{if(e.source===parent&&e.data?.type==='cowtree:apply')c.version=e.data.version});
const later=(id,d)=>{clearTimeout(timers[id]?.[0]);timers[id]=[setTimeout(()=>{delete timers[id];post(d)},300),d]};
const flush=()=>Promise.all(Object.keys(timers).map(id=>{const [t,d]=timers[id];clearTimeout(t);delete timers[id];return post(d)}));
let typed=0;addEventListener('input',()=>typed=Date.now(),true);
addEventListener('message',e=>{if(e.source===parent&&e.data?.type==='cowtree:flush')setTimeout(()=>flush().then(()=>parent.postMessage({type:'cowtree:flushed',id:e.data.id},'*')),Math.max(0,typed+1000-Date.now()))});
for(const e of ['pointerdown','keydown','input'])addEventListener(e,()=>used=true,true);
addEventListener('pagehide',flush);addEventListener('focusout',flush,true);
if(parent===window)addEventListener('DOMContentLoaded',()=>{const bar=document.createElement('p');bar.setAttribute('role','status');bar.textContent='Your notes are saved. To approve or send them, open this mock in cowtree, Design page.';
bar.style.cssText='position:fixed;z-index:2147483647;left:0;right:0;bottom:0;margin:0;padding:10px 16px;background:#1a1917;color:#fff;font:14px sans-serif;text-align:center';document.body.append(bar)});
try{window.localStorage.length}catch(_){
const m=new Map(Object.entries(c.store));
const put=(k,v)=>{if(used)later('k'+k,{key:k,value:v})};
Object.defineProperty(window,'localStorage',{configurable:true,value:{getItem:k=>m.has(String(k))?m.get(String(k)):null,setItem:(k,v)=>{m.set(String(k),String(v));put(String(k),String(v))},removeItem:k=>{m.delete(String(k));put(String(k),null)},clear:()=>{for(const k of [...m.keys()]){m.delete(k);put(k,null)}},key:i=>[...m.keys()][i]??null,get length(){return m.size}}})}
addEventListener('input',e=>{const t=e.target;if(!t.matches?.('textarea:not([readonly]),input[type=url]'))return;
const l=t.labels?.[0]??(t.previousElementSibling?.tagName==='LABEL'?t.previousElementSibling:null);
const words=l?[...l.childNodes].filter(n=>n!==t&&!n.contains?.(t)).map(n=>n.textContent).join(' ').trim():'';
const name=t.getAttribute('aria-label')||words||t.placeholder||t.name||t.id||'Note';
const screen=(name.match(/“(.+?)”/)?.[1]??name).slice(0,120);
const note=t.value;setTimeout(()=>{if(!named)later('s'+screen,{screen,note})})},true)})();
