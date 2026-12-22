import {call, current, listen, read, release, write, project, unpack, checkpoint} from './native.js';
import {followPreferences} from '../js/preferences.js';

const $ = id => document.getElementById(id);
const html = document.documentElement;
const ar = () => html.lang === 'ar';
const t = (en,arabic) => ar() ? arabic : en;
const brand = () => t('Warraq','وَرَّاق');
const tools = [
  ['pdf','qalam','Qalam','قلم','PDF','PDF'],
  ['sheets','daftar','Daftar','دفتر','Spreadsheet','جدول بيانات'],
  ['midad','midad','Midad','مداد','Document','مستند'],
  ['minbar','minbar','Minbar','منبر','Presentation','عرض تقديمي']
];
const templates = [
  [1,'budget','Budget','الميزانية'],[1,'invoice','Invoice','فاتورة'],[1,'attendance','Attendance','الحضور'],
  [2,'letter','Letter','رسالة'],[2,'report','Report','تقرير'],[2,'resume','Résumé','سيرة ذاتية'],
  [3,'pitch','Pitch','عرض مشروع'],[3,'lesson','Lesson','درس'],[3,'event','Event','فعالية']
];
const toolName = i => tools[i][ar()?3:2];
const tabs = [], closed = [];
const panel = $('panel');
let active, listing = {recent:[],drafts:[]}, noticeTimer, exiting=false;
const settingsKey = 'warraq.desktop.v1';
const sessionKey = 'warraq.session.v1';
function stored(key, fallback) {
  try { return JSON.parse(localStorage.getItem(key)) ?? fallback; } catch { return fallback; }
}
const prefs = {restore:true,interval:15,recent:true,scale:100,windows:false,system:false,motion:true,offline:false,secondary:false,...stored(settingsKey,{})};
if(![0,5,15,30,60,120].includes(prefs.interval))prefs.interval=15;
if(![90,100,110,125,150].includes(prefs.scale))prefs.scale=100;
const route = name => /\.(xlsx|xlsm|ods|csv|tsv|json)$/i.test(name) ? 1 :
  /\.(docx|dotx|docm|txt|html?|md|text)$/i.test(name) ? 2 :
  /\.(pptx|ppsx|potx|pptm)$/i.test(name) ? 3 : 0;
const isProject = g => /\.warraq$/i.test(g?.name);
const isWorkbook = g => /\.daftar\.json$/i.test(g?.name);
function el(tag,text,cls) {
  const n = document.createElement(tag);
  if (text!=null) n.textContent = text;
  if (cls) n.className = cls;
  return n;
}
function mark(i) {
  const img = el('img');
  img.src = 'icons/'+tools[i][1]+'.svg';
  img.alt = '';
  return img;
}
const paths = {
  home:'M3 10 12 3 21 10 V21 H15 V14 H9 V21 H3Z', new:'M5 12 H19 M12 5 V19',
  close:'M6 6 18 18 M18 6 6 18', open:'M2 18V5H9L12 8H21V11 M2 19H19L22 11H5Z',
  settings:'M3 6H9 M13 6H21 M3 18H13 M17 18H21 M3 12H5 M9 12H21 M9 4H13V8H9Z M5 10H9V14H5Z M13 16H17V20H13Z',
  palette:'M3 5H21V19H3Z M7 9L10 12L7 15 M13 15H17',
  pin:'M10 4H20V7L18 8L16 14L17 17L7 7Z M12 12L4 20',
  logo:'M2 18L12 5L22 18', back:'M4 12H20 M12 4L4 12L12 20'
};
function icon(key) {
  const ns='http://www.w3.org/2000/svg', svg=document.createElementNS(ns,'svg'), path=document.createElementNS(ns,'path');
  for (const [k,v] of Object.entries({viewBox:'0 0 24 24',width:key==='logo'?30:17,height:key==='logo'?30:17,fill:'none',stroke:'currentColor','stroke-width':key==='logo'?3.5:1.7,'stroke-linejoin':'round','aria-hidden':true})) svg.setAttribute(k,v);
  path.setAttribute('d',paths[key]);
  svg.append(path);
  return svg;
}
function btn(label, run, key, visible=!key, cls='') {
  const b=el('button',null,cls);
  if (key) b.append(icon(key));
  if (visible) b.append(document.createTextNode(label));
  b.title=label;
  b.setAttribute('aria-label',label);
  b.onclick = e => safely(()=>run(e));
  return b;
}
function notify(message) {
  clearTimeout(noticeTimer);
  $('notice').textContent=message;
  $('notice').hidden=false;
  noticeTimer=setTimeout(()=>$('notice').hidden=true,6500);
}
function report(e) {
  const errors = {
    storage:['Could not update local storage. Save a copy.','تعذّر تحديث التخزين المحلي. احفظ نسخة.'],
    missing:['File missing or drive disconnected.','الملف مفقود أو محرك الأقراص غير متصل.'],
    invalid:['Invalid or damaged document.','المستند غير صالح أو تالف.'],
    locked:['File in use by another program.','الملف قيد الاستخدام في برنامج آخر.'],
    permission:['Access denied. Save a copy in another folder.','الوصول مرفوض. احفظ نسخة في مجلد آخر.'],
    large:['File exceeds the safety limit.','حجم الملف يتجاوز الحد الآمن.'],
    unsupported:['Unsupported file type.','صيغة الملف غير مدعومة.'],
    full:['Not enough disk space.','مساحة القرص غير كافية.'],
    foreign:['This project belongs to a different installation or has been altered.','المشروع من تثبيت آخر أو تغيّر محتواه.'],
    conflict:['The file changed on disk. Save a copy.','تغيّر الملف على القرص. احفظ نسخة.'],
    busy:['Another operation is in progress.','هناك عملية أخرى قيد التنفيذ.']
  };
  notify(errors[e?.code] ? t(...errors[e.code]) : e?.message || t('Operation failed. Check the file and try again.','تعذّرت العملية. تحقق من الملف وأعد المحاولة.'));
}
async function safely(run) { try { return await run(); } catch(e){report(e);return false;} }
function dialog(title) {
  if(panel.open) panel.close();
  panel.replaceChildren(el('h2',title));
  panel.setAttribute('aria-label',title);
  panel.showModal();
}
function ask(title,message,options) {
  if(panel.open) return Promise.resolve(null);
  dialog(title);
  const actions=el('div',null,'actions');
  panel.append(el('p',message),actions);
  return new Promise(resolve=>{
    const finish=id=>{panel.oncancel=null;panel.close();resolve(id);};
    panel.oncancel=()=>finish(null);
    for(const [id,label] of [['',t('Cancel','إلغاء')],...options]) actions.append(btn(label,()=>finish(id),null,true,id===options[0][0]?'primary':''));
    actions.firstChild.focus();
  });
}
function menu(title,items,search=false) {
  dialog(title);
  const list=el('div');
  if(search){
    const input=el('input');
    input.type='search'; input.placeholder=title; input.setAttribute('aria-label',title);
    input.oninput=()=>{for(const b of list.children)b.hidden=!b.textContent.toLowerCase().includes(input.value.toLowerCase());};
    input.onkeydown=e=>{if(e.key==='Enter')list.querySelector('button:not([hidden])')?.click();};
    panel.append(input); input.focus();
  }
  for(const [label,run,hint] of items) {
    const b=btn(label,()=>{panel.close();return run();},null,true,'option');
    if(hint)b.append(el('kbd',hint));
    list.append(b);
  }
  panel.append(list,btn(t('Close','إغلاق'),()=>panel.close()));
}
function saveSession() {
  if(current.label==='main'&&!exiting) localStorage.setItem(sessionKey, JSON.stringify(tabs.filter(x=>x.key).map(x=>({key:x.key,pinned:x.pinned}))));
}
function updateStatus() {
  const x=active;
  $('status').replaceChildren();
  if(!x) {
    $('status').append(el('span',t('Local workspace','مساحة عمل محلية')),el('bdi',t('Documents stay on this device','تبقى المستندات على هذا الجهاز')));
    return;
  }
  const state=x.busy || (x.dirty ? x.backed===x.rev ? t('Unsaved · recovery copy ready','غير محفوظ · نسخة الاسترداد جاهزة') : t('Unsaved','غير محفوظ') : x.grant ? isProject(x.grant)||isWorkbook(x.grant) ? t('Saved','محفوظ') : t('Imported · original preserved','مستورد · الأصل محفوظ') : t('New','جديد'));
  $('status').append(el('span',toolName(x.tool)),el('bdi',x.grant?.path||x.name),el('span',state));
  if(x.external)$('status').append(btn(t('Changed on disk…','تغيّر على القرص…'),()=>conflict(x)));
  if(x.api)$('status').append(btn(t('Export','تصدير'),()=>save(x,'export')));
}
function drawTabs() {
  const row=el('div'); row.id='tabs';
  for(const x of tabs) {
    const wrap=el('div',null,'tab'+(x===active?' current':''));
    wrap.dataset.tool=tools[x.tool][1];
    wrap.dataset.theme=html.dataset.theme;
    const title=btn(x.name,()=>select(x),null,false);
    title.append(mark(x.tool),el('bdi',x.name));
    title.title=x.grant?.path||x.name;
    title.setAttribute('aria-pressed',x===active);
    if(x.pinned)title.prepend(icon('pin'));
    if(x.dirty) {title.append('•');title.setAttribute('aria-label',x.name+t(' unsaved',' غير محفوظ'));}
    wrap.append(title,btn(t('Close ','إغلاق ')+x.name,()=>closeTab(x),'close'));
    wrap.onauxclick=e=>{if(e.button===1)safely(()=>closeTab(x));};
    wrap.oncontextmenu=e=>{e.preventDefault();menu(x.name,tabItems(x));};
    // Native WebView file drops own HTML drag events on Windows.
    title.onpointerdown=e=>{
      if(e.button!==0||!e.isPrimary)return;
      const id=e.pointerId;
      let target;
      const cancel=()=>{
        target?.classList.remove('drop');
        title.onpointermove=title.onpointerup=title.onlostpointercapture=title.onpointercancel=null;
        if(title.hasPointerCapture(id))title.releasePointerCapture(id);
        window.removeEventListener('keydown',escape,true);
      };
      const escape=key=>{if(key.key==='Escape')cancel();};
      window.addEventListener('keydown',escape,true);
      title.setPointerCapture(id);
      title.onlostpointercapture=title.onpointercancel=cancel;
      title.onpointermove=move=>{
        if(move.pointerId!==id)return;
        target?.classList.remove('drop');
        target=document.elementFromPoint(move.clientX,move.clientY)?.closest('.tab');
        if(target!==wrap)target?.classList.add('drop');
      };
      title.onpointerup=up=>{
        if(up.pointerId!==id)return;
        const i=Array.from(row.children).indexOf(target);
        cancel();
        if(i<0||target===wrap||!!tabs[i].pinned!==!!x.pinned)return;
        tabs.splice(tabs.indexOf(x),1);tabs.splice(i,0,x);
        drawTabs();saveSession();
      };
    };
    row.append(wrap);
  }
  $('bar').replaceChildren(btn(brand(),()=>select(null),'home',false,active?'':'current'),row,
    btn(t('New · Ctrl+N','جديد · Ctrl+N'),newMenu,'new'),
    btn(t('Open · Ctrl+O','فتح · Ctrl+O'),pick,'open'),
    btn(t('Commands · Ctrl+Shift+P','الأوامر · Ctrl+Shift+P'),palette,'palette'),
    btn(t('Settings · Ctrl+,','الإعدادات · Ctrl+,'),settings,'settings'));
  row.querySelector('.current')?.scrollIntoView({block:'nearest',inline:'nearest'});
  const title=active?active.name+' · '+toolName(active.tool)+' · '+brand():brand();
  if(document.title!==title){document.title=title;current.setTitle(title);}
  updateStatus();
}
function select(x) {
  if(x && !tabs.includes(x))return;
  active=x;
  for(const tab of tabs)tab.frame.classList.toggle('inactive',tab!==x);
  $('home').hidden=!!x; $('frames').hidden=!x;
  drawTabs();
  if(x){x.frame.contentWindow?.focus();safely(()=>checkExternal(x));}
  else safely(refresh);
}
async function refresh(){
  listing=await call('library');
  if(navigator.locks){
    const {held}=await navigator.locks.query();
    listing.drafts=listing.drafts.filter(d=>!held.some(l=>l.name==='draft-'+d.id));
  }
  if(!active)home();
}
function home() {
  const lib=el('div',null,'library'), heading=el('div',null,'line'), title=el('h1'), actions=el('div',null,'actions');
  title.append(icon('logo'),brand());
  actions.append(btn(t('Templates','القوالب'),templateMenu,null,true,'outline'),btn(t('Open file','فتح ملف'),pick,'open',true,'primary'));
  heading.append(title,actions);
  const grid=el('div',null,'tools');
  tools.forEach(([_,key],i)=>{
    const label=t('New ','جديد · ')+tools[i][ar()?5:4];
    const b=btn(toolName(i)+' '+label,()=>create(i),null,false,'tool');
    b.removeAttribute('aria-label'); // Use the two visible lines as the accessible name.
    b.dataset.tool=key;
    b.dataset.theme=html.dataset.theme;
    const text=el('span');
    text.append(el('strong',toolName(i)),el('small',label));
    b.append(mark(i),text);grid.append(b);
  });
  lib.append(heading,grid);
  const drafts=listing.drafts.filter(d=>!tabs.some(x=>x.id===d.id));
  if(drafts.length){
    const area=el('section');area.id='recovery';
    area.append(el('h2',t('Recover unsaved work','استرداد العمل غير المحفوظ')));
    for(const d of drafts){
      const row=el('div',null,'row');
      row.append(btn(d.name,()=>restoreDraft(d)),el('time',date(d.updated)),btn(t('Discard','تجاهل'),async()=>{
        if(await ask(t('Delete recovery copy?','حذف نسخة الاسترداد؟'),d.name,[['yes',t('Delete','حذف')]])){
          const unlock=await lockDraft(d.id);
          try{await call('discard',{id:d.id});}finally{unlock();}
          await refresh();
        }
      }));
      area.append(row);
    }
    lib.append(area);
  }
  const line=el('div',null,'line'), search=el('input');
  search.id='search';search.type='search';search.dir='auto'; search.placeholder=t('Search recent files','البحث في الملفات الأخيرة');
  search.setAttribute('aria-label',search.placeholder);
  const filters=el('div',null,'filters');
  let pinned=false;
  for(const [flag,label] of [[false,t('Recent files','الملفات الأخيرة')],[true,t('Pinned','المثبّتة')]]){
    const button=btn(label,()=>{pinned=flag;filter();});
    button.dataset.pinned=String(flag);
    filters.append(button);
  }
  line.append(filters,search);
  const list=el('div');list.id='list';
  function filter(){
    list.replaceChildren();
    for(const b of filters.children)b.setAttribute('aria-pressed',b.dataset.pinned===String(pinned));
    for(const r of listing.recent.filter(r=>(!pinned||r.pinned)&&r.path.toLowerCase().includes(search.value.trim().toLowerCase()))){
      const row=el('div',null,'row'), name=r.path.split(/[\\/]/).pop();
      const open=btn(name,()=>openRecent(r.id),null,false), info=el('span',null,'cut');
      const path=el('small',r.path);path.dir='ltr';
      info.append(el('bdi',name),path);
      open.append(isProject({name})?icon('logo'):mark(route(name)),info);
      const pin=btn(r.pinned?t('Unpin','إلغاء التثبيت'):t('Pin','تثبيت'),()=>editRecent(r.id,'pin'),'pin');
      pin.setAttribute('aria-pressed',!!r.pinned);
      if(r.pinned)pin.classList.add('outline');
      row.append(open,el('time',Math.ceil(r.size/1024)+' KB · '+date(r.used)),pin,btn(t('Remove from recent files','إزالة من الملفات الأخيرة'),()=>editRecent(r.id,'forget'),'close'));
      list.append(row);
    }
    if(!list.children.length)list.append(el('p',pinned||search.value?t('No matching files','لا توجد ملفات مطابقة'):t('Open a file or drop it anywhere in this window.','افتح ملفًا أو أفلته في أي مكان في هذه النافذة.'),'empty'));
  }
  search.oninput=filter; filter();lib.append(line,list);
  $('home').replaceChildren(lib);
}
function date(ms){return new Date(ms).toLocaleString(html.lang,{dateStyle:'medium',timeStyle:'short'});}
async function editRecent(key,action){await call('edit_recent',{key,action});await refresh();}
function templateMenu(){menu(t('Templates','القوالب'),templates.map(([i,id,en,arabic])=>[t(en,arabic),()=>create(i,id),toolName(i)]));}
function newMenu(){menu(t('New document','مستند جديد'),[...tools.map((_,i)=>[toolName(i),()=>create(i),tools[i][ar()?5:4]]),[t('Templates','القوالب'),templateMenu]]);}
// The document stays mounted. Only its adapter can serialize an editable snapshot.
let presentationTask=Promise.resolve();
window.attachEditor = win => {
  const x = tabs.find(d=>d.frame.contentWindow===win);
  if (!x) throw Error('Unknown editor');
  return Object.freeze({
    get offline(){return prefs.offline;},
    presenting(start){
      document.body.classList.toggle('show',start);
      presentationTask=presentationTask.then(()=>safely(()=>call('presentation',{start,secondary:prefs.secondary})));
    },
    register: api=>x.ready(api),
    loaded(name){ if(name)x.name=name; },
    changed(name){
      if(!x.api || x.loading || !tabs.includes(x))return;
      const redraw=!x.dirty || (name && name!==x.name);
      if(name)x.name=name;
      x.rev++; x.dirty=true;
      if(redraw)drawTabs(); else if(x===active)updateStatus();
      schedule(x);
    },
    home:()=>select(null), create:()=>safely(()=>create(x.tool)), pick:()=>safely(pick),
    duplicate:()=>safely(()=>duplicate(x)), save:()=>safely(()=>save(x)),
    export:(blob,name)=>safely(()=>exportFile(blob,name))
  });
};
window.workspaceLink = path=>{
  const tool=tools.findIndex(([key])=>path.startsWith('/'+key+'/'));
  if(tool<0)select(null);else safely(()=>create(tool));
};
// A recovery copy is offered only when no live window owns it. WebView2
// automatically releases the lock on process exit, including a crash.
async function lockDraft(id){
  if(!navigator.locks)return ()=>{};
  return new Promise((resolve,reject)=>{
    navigator.locks.request('draft-'+id,{ifAvailable:true},lock=>{
      if(!lock){reject({code:'busy'});return;}
      return new Promise(release=>resolve(release));
    }).catch(reject);
  });
}
async function mount(tool,{grant,template,data,draft,file,pinned=false}={}) {
  const frame=el('iframe');
  frame.title=toolName(tool);
  frame.allowFullscreen=true;
  // Keep the editor's own focus, history and viewport alive while it is hidden.
  const x={frame,tool,grant,pinned,name:grant?.name||t('Untitled','بلا عنوان'),id:draft?.id||crypto.randomUUID(),rev:0,
    loading:true,dirty:false,busy:t('Opening…','جارٍ الفتح…')};
  x.unlock=await lockDraft(x.id);
  const ready=new Promise(resolve=>x.ready=resolve);
  tabs.push(x);
  frame.src=tools[tool][0]+'/index.html';
  $('frames').append(frame);
  select(x);
  let timeout;
  try {
    x.api=await Promise.race([ready,new Promise((_,reject)=>timeout=setTimeout(()=>reject({code:'io'}),30000))]);
    if(data)await x.api.restore(data);
    else if(file)await x.api.open(file);
    else await x.api.create(template);
    if(grant)x.name=grant.name;
    x.dirty=!!(data&&!grant || template && template!=='blank');
    x.loading=false;
    x.busy='';
    if(grant)await remember(x);
    if(x.dirty)schedule(x);
    drawTabs();
    if(active===x)frame.contentWindow.focus();
    return x;
  } catch(e) {
    remove(x);
    throw e;
  } finally {clearTimeout(timeout);}
}
async function remember(x) {
  if(prefs.recent)x.key=await safely(()=>call('remember',{id:x.grant.id}));
  saveSession();
}
function create(tool,template) {
  if(prefs.windows && !template && tabs.length)return call('new_window',{tool});
  return mount(tool,{template});
}
async function openGrant(grant,options={}) {
  const existing=tabs.find(x=>x.grant?.path===grant.path);
  if(existing && !options.reload){select(existing);await release(grant);return existing;}
  try {
    if(options.window || prefs.windows && !options.here && tabs.length) {
      await call('new_window',{id:grant.id});
      await release(grant);
      return;
    }
    const bytes=await read(grant);
    if(isProject(grant)) {
      const {tool,data}=unpack(bytes);
      return await mount(tool,{grant,data,pinned:options.pinned});
    }
    return await mount(route(grant.name),{grant,file:new File([bytes],grant.name,{lastModified:grant.modified??Date.now()}),pinned:options.pinned});
  } catch(e){await release(grant);throw e;}
}
async function pick(){
  for(const grant of await call('pick_files'))await safely(()=>openGrant(grant));
}
async function pending(){
  const jobs=await call('pending');
  for(const job of jobs) if(job.Ok)await safely(()=>openGrant(job.Ok));else report(job.Err);
  return jobs.length;
}
async function openRecent(key,options){return openGrant(await call('recent_file',{key}),options);}
async function restoreDraft(draft) {
  const {tool,data}=unpack(await call('recover',{id:draft.id}));
  return mount(tool,{draft,data});
}
async function duplicate(x){
  x.api.commit?.();
  return mount(x.tool,{data:new Blob([await x.api.snapshot()])});
}
async function snapshot(x){return project(x.tool,await x.api.snapshot());}
function schedule(x){
  if(!prefs.interval||x.timer||x.backup||!x.dirty||x.closing)return;
  x.timer=setTimeout(()=>{
    x.timer=null;
    x.backup=safely(async()=>{
      const rev=x.rev;
      await checkpoint(await snapshot(x),x.id,x.name);
      x.backed=rev;
      if(x===active)updateStatus();
    }).finally(()=>{
      x.backup=null;
      if(x.rev!==x.backed)schedule(x);
    });
  },prefs.interval*1000);
}
async function discardDraft(x) {
  clearTimeout(x.timer);x.timer=null;
  await x.backup;
  await call('discard',{id:x.id});
}
async function exportFile(blob,name) {
  const message=/\.pdf$/i.test(name)
    ?t('PDF export flattens objects. Covered text can remain recoverable. Keep a project for editing.','يدمج تصدير PDF العناصر وقد يظل النص المغطى قابلًا للاسترجاع. احتفظ بمشروع للتحرير.')
    :t('Some formatting or features may change. Keep the editable project.','قد يتغيّر التنسيق أو بعض الميزات. احتفظ بالمشروع القابل للتحرير.');
  if(!await ask(t('Export','تصدير'),message,[['ok',t('Export…','تصدير…')]]))return false;
  const result=await write(blob,name);
  if(!result)return false;
  await release(result);
  notify(t('Exported ','تم تصدير ')+result.name);
  return true;
}
async function save(x,mode='save'){
  if(!x?.api||x.busy)return false;
  x.api.commit?.();
  const rev=x.rev;
  x.busy=t('Saving…','جارٍ الحفظ…');updateStatus();
  try {
    if(mode==='export'){
      const file=await x.api.save();
      return await exportFile(file,file.name);
    }
    const target=mode==='save' && (isProject(x.grant)||isWorkbook(x.grant))?x.grant:null;
    if(!target && !await ask(t('Save editable project','حفظ مشروع قابل للتحرير'),
      t('A .warraq project opens with this installation only. Export a PDF or Office copy for sharing or moving to another device.','يُفتح مشروع ‎.warraq بهذا التثبيت فقط. صدّر نسخة PDF أو Office للمشاركة أو النقل لجهاز آخر.'),[['yes',t('Choose location…','اختيار الموقع…')]]))return false;
    const result=isWorkbook(target)
      ? await write(x.api.workbook(),target.name,target)
      : await write(await snapshot(x),x.name.replace(/\.(warraq|daftar\.json|pdf|xlsx|pptx|docx)$/i,'')+'.warraq',target);
    if(!result)return false;
    if(mode==='copy'){await release(result);return true;}
    if(!target)await release(x.grant);
    x.grant=result;x.external=false;
    await remember(x);
    if(rev!==x.rev)return false;
    await discardDraft(x);
    if(rev!==x.rev){schedule(x);return false;}
    x.dirty=false;x.name=result.name;
    x.api.saved?.(result.name.replace(/\.(warraq|daftar\.json)$/i,''));
    return true;
  } catch(e){
    if(e.code==='conflict')x.external=true;
    throw e;
  } finally {
    x.busy='';drawTabs();
    if(x.dirty)schedule(x);
  }
}
async function checkExternal(x) {
  if(!x.grant||x.busy||x.checking)return;
  x.checking=true;
  try{
    x.external=await call('file_changed',{id:x.grant.id});
    if(active===x)updateStatus();
  }finally{x.checking=false;}
}
async function conflict(x) {
  const choice=await ask(t('File changed on disk','تغيّر الملف على القرص'),x.name,[
    ['as',t('Save as…','حفظ باسم…')],...(!x.dirty&&x.key?[['reload',t('Reload','إعادة التحميل')]]:[])]);
  if(choice==='as')return save(x,'as');
  if(choice==='reload' && !x.dirty) {
    const rev=x.rev;
    await openRecent(x.key,{reload:true,here:true});
    if(rev===x.rev)await closeTab(x);
  }
}
function remove(x) {
  clearTimeout(x.timer);
  const i=tabs.indexOf(x);
  if(i<0)return;
  tabs.splice(i,1);x.frame.remove();x.unlock();
  if(active===x)select(tabs[Math.min(i,tabs.length-1)]||null);
  else drawTabs();
  saveSession();
}
async function closeTab(x) {
  if(!x || x.busy || x.closing)return false;
  x.closing=true;
  try{
    if(x.dirty){
      select(x);
      const choice=await ask(t('Save changes?','حفظ التغييرات؟'),x.name,[['save',t('Save','حفظ')],['discard',t('Discard','تجاهل')]]);
      if(!choice || choice==='save' && !await save(x))return false;
    }
    const rev=x.rev;
    await discardDraft(x);
    if(x.rev!==rev)return false;
    if(!exiting) {
      if(x.grant)closed.push({grant:x.grant});
      else if(!x.dirty)closed.push({tool:x.tool});
      if(closed.length>10)await safely(()=>release(closed.shift().grant));
    } else safely(()=>release(x.grant));
    remove(x);
    return true;
  }finally{x.closing=false;if(tabs.includes(x))schedule(x);}
}
async function closeAll(exit=false){
  if(exiting||panel.open)return;
  exiting=exit;
  try {
    const session=[];
    for(const x of [...tabs]){
      if(!await closeTab(x))return;
      if(x.key)session.push({key:x.key,pinned:x.pinned});
    }
    if(exit && !tabs.length){
      await Promise.allSettled(closed.splice(0).map(item=>release(item.grant)));
      if(current.label==='main')localStorage.setItem(sessionKey,JSON.stringify(session));
      await current.destroy();
    }
  }finally{exiting=false;}
}
async function reopen() {
  const last=closed.pop();
  if(!last)return notify(t('No recently closed files','لا توجد ملفات مغلقة مؤخرًا'));
  if(last.grant)return openGrant(last.grant,{here:true});
  return mount(last.tool);
}
function tabItems(x){
  return [
    [t('Save','حفظ'),()=>save(x),'Ctrl+S'],
    [t('Save project as…','حفظ المشروع باسم…'),()=>save(x,'as'),'Ctrl+Shift+S'],
    [t('Save a copy…','حفظ نسخة…'),()=>save(x,'copy')],
    [t('Export','تصدير')+' '+['PDF','XLSX','DOCX','PPTX'][x.tool],()=>save(x,'export')],
    [t('Print','طباعة'),()=>x.api.print(),'Ctrl+P'],
    [t('Duplicate','تكرار'),()=>duplicate(x)],
    [x.pinned?t('Unpin','إلغاء التثبيت'):t('Pin tab','تثبيت اللسان'),()=>{
      x.pinned=!x.pinned;tabs.sort((a,b)=>Number(b.pinned)-Number(a.pinned));drawTabs();saveSession();
    }],
    ...(x.grant?[
      [t('Show in folder','إظهار في المجلد'),()=>call('reveal_file',{id:x.grant.id})],
      [t('Copy path','نسخ المسار'),()=>call('plugin:clipboard-manager|write_text',{text:x.grant.path})],
      [t('Open disk version in new window','فتح نسخة القرص في نافذة جديدة'),()=>call('new_window',{id:x.grant.id})]
    ]:[]),
    [t('Close document','إغلاق المستند'),()=>closeTab(x),'Ctrl+W']
  ];
}
function palette(){
  menu(t('Search commands','البحث في الأوامر'),[
    [t('New document','مستند جديد'),newMenu,'Ctrl+N'],[t('Open file','فتح ملف'),pick,'Ctrl+O'],
    [t('New window','نافذة جديدة'),()=>call('new_window')],
    ...(active?.api?tabItems(active):[]),
    [t('Reopen closed document','إعادة فتح المستند المغلق'),reopen,'Ctrl+Shift+T'],
    [t('Close all','إغلاق الكل'),()=>closeAll()],
    [t('Settings','الإعدادات'),settings,'Ctrl+,']
  ],true);
}
function apply(){
  html.dir=ar()?'rtl':'ltr';
  html.style.backgroundColor='';
  document.body.style.zoom=prefs.scale+'%';
  document.body.style.height=(10000/prefs.scale)+'vh';
  document.body.classList.toggle('motionless',!prefs.motion);
  const theme=html.dataset.theme;
  safely(()=>current.setTheme(theme));
  safely(()=>call('menus',{ar:ar()}));
  drawTabs();
  if(!active)home();
}
function settings(){
  dialog(t('Settings','الإعدادات'));
  function field(label,key,value,choices,change){
    const line=el('label',label),control=el('select');
    for(const [v,text] of choices)control.add(new Option(text,v,false,v===value));
    control.onchange=()=>{
      const val=choices[control.selectedIndex][0];
      if(key)prefs[key]=val;
      change?.(val);
      localStorage.setItem(settingsKey,JSON.stringify(prefs));
      apply();
    };
    line.append(control);panel.append(line);
  }
  const bool=[[true,t('On','تشغيل')],[false,t('Off','إيقاف')]];
  field(t('Language','اللغة'),null,html.lang,[['en','English'],['ar','العربية']],lang=>{
    html.lang=lang;localStorage.setItem('qalam.lang',lang);settings();
  });
  field(t('Theme','المظهر'),null,prefs.system?'auto':html.dataset.theme,[['light',t('Light','فاتح')],['dark',t('Dark','داكن')],['auto',t('System','النظام')]],theme=>{
    prefs.system=theme==='auto';setTheme(prefs.system?systemTheme():theme);
  });
  field(t('Interface scale','حجم الواجهة'),'scale',prefs.scale,[90,100,110,125,150].map(n=>[n,n+'%']));
  field(t('Animations','الحركات'),'motion',prefs.motion,bool);
  field(t('Block online tools','حظر الأدوات المتصلة بالإنترنت'),'offline',prefs.offline,bool);
  field(t('Present on another display if available','العرض على شاشة أخرى إن وُجدت'),'secondary',prefs.secondary,bool);
  field(t('Open files in','فتح الملفات في'),'windows',prefs.windows,[[false,t('Tabs','ألسنة')],[true,t('Windows','نوافذ')]]);
  field(t('Remember recent files','تذكّر الملفات الأخيرة'),'recent',prefs.recent,bool);
  field(t('Restore recent tabs on startup','استعادة الألسنة عند البدء'),'restore',prefs.restore,bool);
  field(t('Recovery copies','نسخ الاسترداد'),'interval',prefs.interval,[0,5,15,30,60,120].map(n=>[n,n?n+t(' seconds',' ثوانٍ'):t('Off','إيقاف')]),()=>{
    for(const x of tabs){clearTimeout(x.timer);x.timer=null;schedule(x);}
  });
  panel.append(btn(t('Clear recent files','مسح الملفات الأخيرة'),async()=>{
    panel.close();
    if(await ask(t('Clear list?','مسح القائمة؟'),t('Your files will stay on disk.','ستبقى ملفاتك على القرص.'),[['clear',t('Clear','مسح')]])){
      await editRecent(0,'clear');for(const x of tabs)x.key=null;saveSession();
    }
  }),el('p',brand()+' 0.1.0 · Tauri 2 · '+t('Local recovery never overwrites originals.','لا تستبدل نسخ الاسترداد المحلية الملفات الأصلية.')),
  btn(t('Done','تم'),()=>panel.close(),null,true,'primary'));
}
const dark=matchMedia('(prefers-color-scheme:dark)');
const systemTheme=()=>dark.matches?'dark':'light';
function setTheme(theme){html.dataset.theme=theme;localStorage.setItem('qalam.theme',theme);}
dark.onchange=()=>{if(prefs.system){setTheme(systemTheme());apply();}};
followPreferences(lang=>{html.lang=lang;apply();},theme=>{html.dataset.theme=theme;apply();});
async function command(id){
  if(panel.open || exiting || document.body.classList.contains('show'))return;
  switch(id){
    case 'new':return newMenu();
    case 'window':return call('new_window');
    case 'open':return pick();
    case 'home':return select(null);
    case 'palette':return palette();
    case 'settings':return settings();
    case 'reopen':return reopen();
    case 'all':return closeAll();
    case 'exit':return current.close();
    case 'fullscreen':return current.setFullscreen(!await current.isFullscreen());
    case 'next':case 'prev':if(tabs.length)select(tabs[(tabs.indexOf(active)+(id==='next'?1:tabs.length-1))%tabs.length]);return;
  }
  if(!active?.api||active.loading)return;
  switch(id){
    case 'close':return closeTab(active);
    case 'print':return active.api.print();
    case 'save':case 'as':case 'copy':case 'export':return save(active,id);
    case 'start':case 'here':return active.api.present?.(id==='here');
  }
}
window.workspaceKey=e=>{
  if(e.isComposing || e.defaultPrevented)return;
  if(document.body.classList.contains('show') && (e.ctrlKey||e.metaKey||['F5','F11'].includes(e.key))){
    e.preventDefault();return;
  }
  if((e.ctrlKey||e.metaKey)&&e.code==='KeyR'||e.key==='F5'&&active?.tool!==3||
    e.altKey&&['ArrowLeft','ArrowRight'].includes(e.key)&&!e.target.closest?.('input,textarea,[contenteditable]')){
    e.preventDefault();return;
  }
  if(e.altKey)return;
  let id;
  if(e.ctrlKey||e.metaKey)id=(e.shiftKey?{KeyS:'as',KeyW:'exit',KeyT:'reopen',KeyP:'palette',Tab:'prev'}:
    {KeyN:'new',KeyO:'open',KeyS:'save',KeyW:'close',KeyP:'print',Comma:'settings',Tab:'next'})[e.code];
  else if(e.key==='F11')id='fullscreen';
  else if(e.key==='F5' && active?.tool===3)id=e.shiftKey?'here':'start';
  if(!id)return;
  e.preventDefault();e.stopImmediatePropagation();
  if(!e.repeat || id==='next'||id==='prev')safely(()=>command(id));
};
addEventListener('keydown',window.workspaceKey,true);
addEventListener('focus',()=>{if(active)safely(()=>checkExternal(active));else safely(refresh);});
addEventListener('storage',e=>{if(e.key===settingsKey){Object.assign(prefs,stored(settingsKey,{}));apply();}});
panel.addEventListener('click',e=>{
  if(e.target!==panel||panel.oncancel)return;
  const r=panel.getBoundingClientRect();
  if(e.clientX<r.left||e.clientX>r.right||e.clientY<r.top||e.clientY>r.bottom)panel.close();
});
async function start(){
  if(prefs.system)setTheme(systemTheme());
  apply();
  await current.onCloseRequested(e=>{e.preventDefault();safely(()=>closeAll(true));});
  await listen('command',e=>safely(()=>command(e.payload)));
  await listen('open-files',()=>safely(pending));
  await refresh();
  const tool=new URLSearchParams(location.search).get('new');
  if(tool!==null && /^[0-3]$/.test(tool))await mount(Number(tool));
  if(!await pending() && !listing.drafts.length && current.label==='main' && prefs.restore && prefs.recent) {
    const session=stored(sessionKey,[]);
    if(Array.isArray(session))for(const {key,pinned} of session)if(listing.recent.some(r=>r.id===key))await safely(()=>openRecent(key,{here:true,pinned}));
  }
}
safely(start);
