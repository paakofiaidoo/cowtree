(()=>{const c=__CONFIG__;let used=false;const timers={};
const post=d=>fetch(c.url,{method:'POST',mode:'no-cors',body:JSON.stringify({version:c.version,at:Date.now(),...d})}).catch(()=>{});
const later=(id,d)=>{clearTimeout(timers[id]?.[0]);timers[id]=[setTimeout(()=>{delete timers[id];post(d)},300),d]};
const flush=()=>{for(const id in timers){clearTimeout(timers[id][0]);post(timers[id][1]);delete timers[id]}};
for(const e of ['pointerdown','keydown','input'])addEventListener(e,()=>used=true,true);
addEventListener('pagehide',flush);addEventListener('focusout',flush,true);
try{window.localStorage.length}catch(_){
const m=new Map(Object.entries(c.store));
const put=(k,v)=>{if(used)later('k'+k,{key:k,value:v})};
Object.defineProperty(window,'localStorage',{configurable:true,value:{getItem:k=>m.has(String(k))?m.get(String(k)):null,setItem:(k,v)=>{m.set(String(k),String(v));put(String(k),String(v))},removeItem:k=>{m.delete(String(k));put(String(k),null)},clear:()=>{for(const k of [...m.keys()]){m.delete(k);put(k,null)}},key:i=>[...m.keys()][i]??null,get length(){return m.size}}})}
addEventListener('input',e=>{const t=e.target;if(!t.matches?.('textarea:not([readonly]),input[type=url]'))return;
const l=t.labels?.[0]??(t.previousElementSibling?.tagName==='LABEL'?t.previousElementSibling:null);
const words=l?[...l.childNodes].filter(n=>n!==t&&!n.contains?.(t)).map(n=>n.textContent).join(' ').trim():'';
const name=t.getAttribute('aria-label')||words||t.placeholder||t.name||t.id||'Note';
const screen=(name.match(/“(.+?)”/)?.[1]??name).slice(0,120);
later('s'+screen,{screen,note:t.value})},true)})();
