'use strict';
const $ = (q, scope=document) => scope.querySelector(q);
const area = $('#main'), dialog = $('#modal'), wait = $('#wait');
const escapeMap = { '&':'&amp;', '<':'&lt;', '>':'&gt;', '"':'&quot;', "'":'&#39;' };
const esc = x => String(x??'').replace(/[&<>"']/g, c=>escapeMap[c]);
const icon = name => `<svg class="ic" aria-hidden="true" focusable="false"><use href="#i-${name}"></use></svg>`;
const btn = (act, text, mark='', cls='', extra='') =>
    `<button type="button" class="btn ${cls}" data-do="${act}" ${extra}>${mark?icon(mark):''}${esc(text)}</button>`;
const ib = (act, title, mark, extra='')=>btn(act,'',mark,'icon-button',`title="${esc(title)}" aria-label="${esc(title)}" ${extra}`);
const field = (label, id, value='', placeholder='', attrs='')=>
    `<label class="field" for="${id}"><span>${esc(label)}</span><input id="${id}" value="${esc(value)}" placeholder="${esc(placeholder)}" autocomplete="off" spellcheck="false" ${attrs}></label>`;
const toggle = (id, title, hint, checked, mark='')=>
    `<label class="toggle">${mark?`<span class="tile small">${icon(mark)}</span>`:''}<span class="stack"><b>${esc(title)}</b><small>${esc(hint)}</small></span>
    <input id="${id}" type="checkbox" role="switch" aria-label="${esc(title)}" ${checked?'checked':''}><span class="switch">${icon('check')}</span></label>`;
const heading = (title, tools='',back='')=>
    `<header class="heading"><div>${back?ib(back,'返回','arrow-back'):''}<h1>${esc(title)}</h1></div>
    <div class="tools">${tools||`<span class="local">${icon('computer')}本地模式</span>`}</div></header>`;
const starter = (title, desc, action, label, mark)=>
    `<div class="empty"><span class="tile big">${icon(mark)}</span><h2>${esc(title)}</h2><p>${esc(desc)}</p>${btn(action,label,'','tonal')}</div>`;
const dateString = ms=>new Date(ms).toLocaleString('zh-CN',{hour12:false});
const fileName = p=>String(p).split(/[\\/]/).pop();
const mac = ()=>data.platform==='macos';
const appKind = ()=>mac()?'.app':'EXE';
const terminal = ()=>mac()?'Mac 终端':'PowerShell';
const pathJoin = (dir,file)=>dir.replace(/[\\/]+$/,'')+(mac()?'/':'\\')+file;
const shorten = (s,n=40)=>s.length>n?s.slice(0,n-1)+'…':s;
const cleanLabel = s=>String(s).replace(/[\uE000-\uF8FF]/gu,'').trim() || '未命名控件';
const appBy = id=>data.apps.find(a=>a.id===id);
const quoteArg = str=>"'"+String(str).replaceAll("'",mac()?"'\\''":"''")+"'";
const cli = ()=>`${mac()?'':'& '}${quoteArg(data.cli)} --json`;
const code = (text, title='复制命令')=>`<div class="code-box"><code>${esc(text)}</code>${ib('copy',title,'content-copy')}</div>`;
const pages = [
    ['connect','接入软件','add-box'],['library','软件库','grid-view'],['actions','动作库','account-tree'],
    ['history','调用记录','history'],['help','帮助','help'],['settings','设置','settings']
];
const handles = Object.create(null);
const pending = new Map();
let ticket = 0, working = false, notice, data = {apps:[],prefs:{},history:[]};
let view='connect', current='', tabBefore='library', form=null, scanData=null, editor=null;
let promptState=null, dialogSubmit=null;

function message(text, fail=false) {
    clearTimeout(notice);
    const host=$('#toasts');
    (dialog.open?dialog:document.body).append(host);
    host.innerHTML = `<div class="toast ${fail?'problem':''}">${icon(fail?'warning':'check-circle')}<span>${esc(text)}</span></div>`;
    notice=setTimeout(()=>{host.innerHTML='';},fail?7000:3200);
}
function failure(err) {
    const detail=err?.message||String(err);
    const text=err?.code?`${detail}（${err.code}）`:detail;
    if (dialog.open) {
        const target=$('.modal-error',dialog);
        if(target){target.hidden=false; target.textContent=text;return;}
    }
    message(text,true);
}
function safe(job){return Promise.resolve().then(job).catch(failure);}
async function ask(type, fields={}, status='正在处理…'){
    const n=++ticket;
    const raw=JSON.stringify({ticket:n,request:{type,...fields}});
    if (new TextEncoder().encode(raw).length>1000000) throw new Error('请求过大，请缩短输入。');
    const handle=new Promise((resolve,reject)=>pending.set(n,{resolve,reject}));
    if(working){pending.delete(n);throw new Error('请等待当前操作完成。');}
    working=true;
    document.body.dataset.busy='true';
    const timer=setTimeout(()=>{
        wait.innerHTML=`<span class="loader"></span>${esc(status)}`;
        (dialog.open?dialog:document.body).append(wait); wait.hidden=false;
    },240);
    try{
        if(!window.ipc)throw new Error('本页面需要从 everythingcli 桌面客户端打开。');
        window.ipc.postMessage(raw);
        if(type!=='snapshot')return await handle;
        const timeout=setTimeout(()=>pending.get(n)?.reject(new Error('本地软件库未响应，请检查数据目录后重试。')),20000);
        try{return await handle;}finally{clearTimeout(timeout);}
    }finally{
        clearTimeout(timer);pending.delete(n);wait.hidden=true;working=false;
        delete document.body.dataset.busy;
    }
}
window.receive=msg=>{
    if(msg.dropPath){
        if(working || dialog.open || editor) return;
        safe(()=>scan(msg.dropPath));return;
    }
    const req=pending.get(msg.ticket);
    if(!req)return;
    msg.result.ok?req.resolve(msg.result):req.reject(msg.result.error);
};
function releaseOverlays(){
    const host=$('#toasts');
    if(host){document.body.append(host);host.innerHTML='';}
    document.body.append(wait);
}
function shut(){
    releaseOverlays();
    if(dialog.open)dialog.close();
    dialogSubmit=null;
}
function modal(title, body, okText='', submit=null, options={}){
    releaseOverlays();
    dialog.className=options.wide?'wide':'';
    dialog.innerHTML=`<div class="modal-top"><h2 id="modal-title">${esc(title)}</h2>${ib('close','关闭','close')}</div>
        <div class="modal-body">${body}<div class="modal-error" role="alert" hidden></div></div>
        <div class="modal-actions">${btn('close',options.cancel|| (okText?'取消':'完成'),'','text')}
        ${okText?btn('submit',okText,'',options.danger?'danger':'primary'):''}</div>`;
    dialogSubmit=submit;
    if(!dialog.open) dialog.showModal();
    const input=$('input:not([type="checkbox"])',dialog);
    if(input)input.focus();else $('[data-do=close]',dialog)?.focus();
}
dialog.addEventListener('cancel',ev=>{ev.preventDefault();if(!working)shut();});
dialog.addEventListener('click',ev=>{
    if(ev.target!==dialog||working)return;
    const r=dialog.getBoundingClientRect();
    if(ev.clientX<r.left||ev.clientX>r.right||ev.clientY<r.top||ev.clientY>r.bottom)shut();
});
const systemTheme=matchMedia('(prefers-color-scheme: dark)');
systemTheme.addEventListener('change',theme);
function theme(){
    document.documentElement.classList.toggle('night',systemTheme.matches);
    const p=data.prefs;
    document.documentElement.dataset.theme=p.theme||'system';
    document.documentElement.classList.toggle('reduce',!!p.reduceMotion);
    document.documentElement.classList.toggle('opaque',!!p.solid);
}
async function sync(){
    data=await ask('snapshot',{},'正在加载本地软件库…');
    theme();
}
function draw(reset=true){
    const active=view==='detail'?tabBefore:view==='teach'?'actions':view;
    $('#nav').innerHTML=pages.map(([id,title,mark],n)=>`${n===4?'<div class="spacer"></div>':''}
        <button type="button" data-do="nav" data-view="${id}" ${id===active?'aria-current="page"':''}>
        ${icon(mark+(id===active?'-fill1':''))}<span>${title}</span></button>`).join('');
    if(view==='detail'&&!appBy(current))view='library';
    area.innerHTML=({
        connect:connectPage,library:libraryPage,detail:detailPage,actions:actionsPage,
        history:historyPage,help:helpPage,settings:settingsPage,teach:teachPage
    })[view]();
    if(reset)area.scrollTop=0;
}
async function go(name,id,force=false){
    if(editor&&name!=='teach'&&editor.steps.length&&!force){
        modal('离开示范？','<p>当前草稿尚未授权。离开将丢弃步骤，已经创建的试运行文件不会被删除。</p>','离开',()=>go(name,id,true));
        return;
    }
    shut();
    if(name!=='teach'){editor=null;await ask('discard');}
    if(name!=='connect')await sync();
    if(id)current=id;
    view=name; draw();
}
function directoryLine(value,act,placeholder='选择授权目录'){
    return `<div class="path-line"><span title="${esc(value)}">${esc(value||placeholder)}</span>${btn(act,value?'更换目录':'选择目录','folder-open','text')}</div>`;
}
async function pick(kind,start,name){
    return (await ask('pick',{kind,start:start||null,name:name||null},'等待系统文件选择器…')).path;
}
handles.nav=el=>go(el.dataset.view);
handles.close=shut;
handles.submit=()=>dialogSubmit?.();
handles.toConnect=()=>go('connect');
handles.toLibrary=()=>go('library');
handles.copy=async el=>{
    const text=$('code',el.closest('.code-box')).textContent;
    try{
        if(!navigator.clipboard)throw new Error('clipboard');
        await navigator.clipboard.writeText(text);
    }catch{
        const temp=document.createElement('textarea');
        temp.className='clipboard';temp.value=text;
        (dialog.open?dialog:document.body).append(temp);
        temp.select();const copied=document.execCommand('copy');temp.remove();
        if(!copied){throw new Error('请选中命令并按 Ctrl+C 复制。');}
    }
    message('已复制到剪贴板');
};
document.addEventListener('click',event=>{
    if(!working&&!event.target.closest('label,input')&&event.target.closest('.candidates tbody tr')){
        const input=$('input',event.target.closest('tr'));
        if(input && !input.disabled&&!input.checked)input.click();
    }
    const item=event.target.closest('[data-do]');
    if(!item||item.disabled||working)return;
    const fn=handles[item.dataset.do];
    if(fn)safe(()=>fn(item));
});
document.addEventListener('keydown',event=>{
    if(event.key==='Enter'&&event.target.tagName==='INPUT'&&event.target.type==='text'&&!event.isComposing&&!working){
        if(dialog.open&&dialogSubmit){event.preventDefault();safe(dialogSubmit);}
        else if(event.target.id==='scan-path'){event.preventDefault();safe(handles.scanTyped);}
    }
});
document.addEventListener('contextmenu',event=>{
    if(!event.target.closest('input, textarea, code, pre'))event.preventDefault();
});
async function bootstrap(){
    try{
        await sync();
        const path=data.initial;
        if(data.apps.length&&!path)view='library';
        draw();
        if(path)await scan(path);
        if(data.renderCheck && area.children.length>0 && $('#nav').children.length>0){
            await new Promise(done=>requestAnimationFrame(()=>requestAnimationFrame(done)));
            await ask('rendered');
        }
    }catch(e){
        if(!$('#nav').children.length){
            area.innerHTML=heading('无法打开软件库')+`<div class="error-area">${esc(e.message||e)}</div>${btn('retry','重新加载','refresh','primary')}`;
        }else failure(e);
    }
}
handles.retry=bootstrap;
