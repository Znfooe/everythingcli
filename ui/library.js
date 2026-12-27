function appRow(a) {
    return `<button type="button" class="list-row browse" data-do="detail" data-id="${esc(a.id)}">
        <span class="tile">${icon(a.archive?'folder-zip':'grid-view')}</span>
        <span class="stack"><strong>${esc(a.name)}</strong><small title="${esc(a.path)}">${esc(a.path)}</small></span>
        <code>${esc(a.id)}</code><span class="muted">${a.actions.length} 个动作</span>
        <span class="badge ${a.available?'':'unavailable'}">${a.available?'已接入':'入口缺失'}</span>${icon('chevron-right')}</button>`;
}
function libraryPage(){
    return heading('软件库',ib('reload','刷新软件库','refresh')+btn('toConnect','接入软件','add','primary'))+
    (!data.apps.length?starter('还没有接入软件','选中主程序，再决定外部客户端可以使用哪些动作。','toConnect','选择软件','grid-view'):
    `<div class="section-title"><h2>已接入 · ${data.apps.length}</h2>${filterField('按名称或标识筛选')}</div>
        <div class="list-box">${data.apps.map(appRow).join('')}</div><div id="no-match" hidden>没有匹配的软件。</div>
        <p class="hint">“已接入”表示路径存在。执行前会重新核对程序内容，软件更新后需要重新授权。</p>`);
}
function filterField(hint){
    return `<label class="search">${icon('search')}<input type="search" id="filter" placeholder="${hint}" aria-label="${hint}"></label>`;
}
function actionTitle(a,other){
    return `<span class="tile">${icon(({launch:'play-arrow',archive:'folder-zip',uia:'touch-app',controls:'visibility'})[a.type]||'terminal')}</span>
        <span class="stack"><b>${esc(a.title)}</b><small>${other?esc(other)+' · ':''}${esc(a.name)}${a.type==='uia'?' · 已验证界面流程':''}</small></span>`;
}
function actionRow(app,act,all=false){
    const attrs=`data-id="${esc(app.id)}" data-action="${esc(act.name)}"`;
    const desc=act.writeRoot?'新建文件':act.readRoot?'读取文件':act.type==='uia'?'界面操作':act.type==='launch'?'启动':'控件名称';
    return `<div class="list-row action-row" data-match="${esc(app.name+' '+app.id)}">
        ${actionTitle(act,all?app.name:null)}
        <span class="muted type-hint">${esc(desc)}</span>
        <div class="tools compact">
        ${btn('command','查看命令','terminal','text',attrs)}
        ${btn('run','运行','play-arrow','tonal',attrs+(!app.available?' disabled':''))}
        ${act.type==='uia'?ib('editFlow','查看或复制流程','edit',attrs):''}
        ${act.type==='uia'?ib('forget','移除动作','delete',attrs):''}
        </div></div>`;
}
function detailPage(){
    const app=appBy(current);
    const demo=app.path===data.example;
    const player=app.available && /player|music|音乐|播放器/i.test(app.name+' '+fileName(app.path)) &&
        data.playerExample && !app.flows['read-nav'];
    const guide=!app.actions.some(a=>a.type==='uia');
    return heading(app.name,btn('permissions','管理权限','tune','text',!app.available?'disabled':'')+btn('teach','示范动作','add','primary',!app.available?'disabled':''),'backList')+`
    <div class="identity">
        <span class="tile">${icon('grid-view')}</span><div class="stack">
        <b>${esc(fileName(app.path))}${app.version?' · '+esc(app.version):''}</b>
        <small title="${esc(app.path)}">${esc(app.path)}</small></div>
        <span class="badge ${app.available?'':'unavailable'}">${app.available?'已接入':'入口缺失'}</span></div>
    ${app.available?'':`<p class="warning">找不到已登记的主程序。请移除该接入，重新选择并授权新位置。</p>`}
    ${demo&&guide&&app.available?`<div class="suggestion"><div class="stack"><b>试着为 LabelDesk 添加导出命令</b>
        <small>打开一个编辑器窗口，载入三步示范。试运行后，由你确认是否保存。</small></div>
        ${btn('demoTeach','开始示范','touch-app','tonal')}</div>`:''}
    ${player?`<div class="suggestion"><div class="stack"><b>为播放器添加只读命令</b>
        <small>先打开播放器并停在首页。载入时查找“首页”控件，试运行只读取文字，不控制播放。</small></div>
        ${btn('playerTeach','载入只读示范','visibility','tonal')}</div>`:''}
    <div class="section-title"><h2>可用动作 · ${app.actions.length}</h2>${btn('importFlow','导入草稿','file-open','text')}</div>
    ${app.actions.length?`<div class="list-box">${app.actions.map(a=>actionRow(app,a)).join('')}</div>`:
        '<p class="hint">暂无动作。可以管理权限，或在打开目标窗口后示范一个动作。</p>'}
    <div class="section-title"><h2>让外部 AI 查看动作</h2>${btn('settings','连接设置','link','text')}</div>
    ${code(`${cli()} apps describe ${app.id}`)}
    <p class="hint">在 ${terminal()} 中运行。界面流程要求目标软件已打开，且控件出现在对应窗口中。</p>
    <div class="page-end"><span>${icon('verified-user')}撤销接入不会删除软件和文件。</span>${btn('remove','撤销接入','delete','text risky')}</div>`;
}
function actionsPage(){
    const rows=data.apps.flatMap(a=>a.actions.map(act=>actionRow(a,act,true)));
    return heading('动作库',ib('reload','刷新动作库','refresh')+btn('toLibrary','管理软件','grid-view','tonal'))+
        (rows.length?`<div class="section-title"><h2>已授权 · ${rows.length}</h2>${filterField('按软件、动作或命令筛选')}</div>
        <div class="list-box">${rows.join('')}</div><div id="no-match" hidden>没有匹配的动作。</div>
        <p class="hint">点击编辑图标查看、复制或导出已验证的界面流程。导入时会重新请求授权。</p>`:
        starter('暂无可调用的动作','在软件详情中选择“示范动作”，即可添加自定义命令。','toLibrary','打开软件库','account-tree'));
}
document.addEventListener('input',event=>{
    if(event.target.id!=='filter')return;
    const q=event.target.value.toLowerCase().trim();
    const rows=[...area.querySelectorAll('.list-row')];
    rows.forEach(el=>{el.hidden=!(el.textContent+(el.dataset.match||'')).toLowerCase().includes(q);});
    $('#no-match').hidden=rows.some(el=>!el.hidden);
});
handles.reload=async()=>{await sync();draw(false);};
handles.detail=el=>{tabBefore='library';return go('detail',el.dataset.id);};
handles.backList=()=>go(tabBefore);
handles.remove=()=>{
    const app=appBy(current);
    modal('撤销接入',`<p>将移除 <b>${esc(app.name)}</b> 的 ${app.actions.length} 个动作和本机授权。软件及已生成的文件将保留。</p><p>如需复用，请先导出界面流程。</p>`,
        '撤销接入',async()=>{await ask('remove',{id:current});await go('library');message('已撤销接入');},{danger:true});
};
handles.forget=el=>{
    const {id,action}=el.dataset;
    modal('移除动作',`<p>移除 <b>${esc(id)} ${esc(action)}</b> 的定义和授权？重新使用时需要再次示范或导入。</p>`,
        '移除',async()=>{await ask('forget',{id,action});shut();await sync();draw(false);message('动作已移除');},{danger:true});
};
function commandLine(id,act,params={}){
    const ext=kind=>kind.replace(/^new-/,'').replace(/-path$/,'');
    const parts=[cli(),id,act.name];
    for(const [key,kind] of Object.entries(act.required)){
        if(key!=='archive')parts.push(key);
        const arg=key.replace(/^--/,'');
        const sample=arg==='out'?pathJoin(act.writeRoot,`sample.${ext(kind)}`):kind==='existing-file'?pathJoin(act.readRoot,arg==='archive'?'sample.zip':'input.txt'):'样品 01';
        parts.push(quoteArg(params[arg]||sample));
    }
    return parts.join(' ');
}
handles.command=el=>{
    const {id,action}=el.dataset;
    const def=appBy(id).actions.find(a=>a.name===action);
    modal(def.title,`<p>${terminal()} 示例${Object.keys(def.required).length?'，运行前请替换参数':''}</p>
        ${code(commandLine(id,def))}
        ${def.readRoot?`<p>读取目录：${esc(def.readRoot)}</p>`:''}
        ${def.writeRoot?`<p>新建目录：${esc(def.writeRoot)}，不可覆盖。</p>`:''}
        ${def.type==='uia'?'<p>请先打开目标窗口，保证界面处于与示范时相同的状态。</p>':''}
        <h3>MCP 工具名</h3>${code(id+'__'+action,'复制工具名')}`, '', null,{wide:true});
};
function inputFields(def,isTrial){
    const params=Object.entries(def.required);
    return params.map(([key,kind],index)=>{
        const name=key.replace(/^--/,'');
        const out=kind.startsWith('new-'),path=kind!=='string';
        let initial='';
        if(out)initial=pathJoin(def.writeRoot,`everythingcli-${Date.now()}.${kind.slice(4,-5)}`);
        if(!path&&isTrial)initial='样品 01';
        const label=path?(out?'新文件路径':'输入文件'):'文本参数';
        return `<div class="pick-field">${field(label+' · '+key,'param-'+index,initial,path?'请填写绝对路径':'请输入文字',`data-param="${esc(name)}" type="text"`)}
        ${path?ib('pickParam','选择文件','folder-open',`data-index="${index}" data-mode="${out?'out':'file'}"`):''}</div>`;
    }).join('');
}
handles.pickParam=async el=>{
    const {index,mode}=el.dataset,input=$('#param-'+index,dialog);
    const {def}=promptState;
    const p=await pick(mode,mode==='out'?def.writeRoot:def.readRoot,mode==='out'?fileName(input.value):null);
    if(p)input.value=p;
};
function values(){
    return Object.fromEntries([...dialog.querySelectorAll('[data-param]')].map(el=>[el.dataset.param,el.value]));
}
function outcome(result){
    const {preview,ok,...fields}=result;
    return `${preview?`<img alt="本次新建的标签" class="preview" src="${esc(preview)}">`:''}
        <pre>${esc(JSON.stringify(fields,null,2))}</pre>`;
}
function requestAction(id,def,plan=null){
    promptState={id,def};
    const trial=!!plan;
    const info=trial?'试运行会实际操作已选软件。请核对窗口、步骤及文件位置。':
        def.type==='uia'?'请确认目标窗口已经打开，并处在示范时的位置。':
        def.type==='controls'?'仅读取当前窗口中可见的控件名称，不读取密码和编辑框的值。':'仅允许访问授权目录内的文件。';
    modal(trial?'试运行 · '+def.title:def.title,`<p class="intro">${esc(info)}</p>
        ${inputFields(def,trial)}${def.writeRoot?`<p class="hint">仅在 ${esc(def.writeRoot)} 中新建，不覆盖同名文件。</p>`:''}
        ${def.readRoot?`<p class="hint">只读取 ${esc(def.readRoot)} 中的文件。</p>`:''}
        ${trial?'':code(commandLine(id,def))}`,
        trial?'开始试运行':'运行',async()=>{
            const args=values();
            const result=await (trial?ask('trial',{id,flow:plan,args},'正在执行并验证界面流程…'):ask('run',{id,action:def.name,args},'正在调用已授权的动作…'));
            if(trial){
                modal('请核对试运行结果',`<p>确认结果符合预期，才会将该动作开放给外部客户端。试用参数不会保存在流程中。</p>${outcome(result)}`,
                    '确认并授权',async()=>{
                        await ask('publish');
                        const where=editor.id;editor=null;tabBefore='library';await go('detail',where,true);
                        message('动作已授权。下次可以换参数直接执行。');
                    },{wide:true,cancel:'返回修改'});
            }else{
                modal('执行结果',`${outcome(result)}${code(commandLine(id,def,args))}`,'',null,{wide:true});
            }
        },{wide:true});
}
handles.run=async el=>{
    const {id,action}=el.dataset;
    if(action==='launch'){
        await ask('run',{id,action,args:{}},'正在验证并启动程序…');
        message('已发出启动请求');return;
    }
    requestAction(id,appBy(id).actions.find(a=>a.name===action));
};
function historyPage(){
    return heading('调用记录',ib('reload','刷新记录','refresh')+btn('clear','清空记录','delete','text',!data.history.length?'disabled':''))+
        (data.history.length?`<p class="intro">保留最近 200 条摘要，不记录参数、文件内容或界面文字。</p>
        <div class="table-wrap"><table class="history"><thead><tr><th>时间</th><th>软件标识</th><th>动作</th><th>结果</th></tr></thead>
        <tbody>${data.history.map(h=>`<tr><td class="nums">${dateString(h.time)}</td><td>${esc(h.app)}</td><td>${esc(h.action)}</td>
        <td><span class="badge ${h.code==='OK'?'':'unavailable'}" title="${esc(h.code)}">${h.code==='OK'?'成功':esc(h.code)}</span></td></tr>`).join('')}</tbody></table></div>`:
        starter('暂无调用记录','从软件库运行一个动作，或通过命令行调用。','toLibrary','打开软件库','history'));
}
handles.clear=()=>modal('清空记录','<p>仅删除本机的调用摘要，已接入的软件和授权不受影响。</p>','清空',async()=>{
    await ask('clear');shut();await sync();draw();message('记录已清空');
},{danger:true});
function settingsPage(){
    const p=data.prefs;
    const config={mcpServers:{everythingcli:{command:data.cli,args:['mcp'],env:{EVERYTHINGCLI_HOME:data.home}}}};
    return heading('设置')+`<div class="section-title"><h2>外观</h2></div><div class="grant-box">
        <div class="setting-line"><b>主题</b><div class="segments">${[['system','跟随系统','contrast'],['light','浅色','light-mode'],['dark','深色','dark-mode']].map(([k,s,i])=>btn('theme',s,i,'segment',`data-key="${k}" aria-pressed="${p.theme===k}"`)).join('')}</div></div>
        ${toggle('solid','减少透明效果','将目录工具栏上的透色按钮改为实色。',p.solid)}
        ${toggle('reduceMotion','减少动态效果','跟随系统的减少动效偏好，也可以手动开启。',p.reduceMotion)}
    </div>
    ${mac()?'<div class="section-title"><h2>访问其他应用的窗口</h2></div><p>仅在使用界面示范时需要“辅助功能”权限。请在系统设置 → 隐私与安全性中，按提示授权实际发起操作的应用。桌面端、终端和外部客户端的权限可能不同。</p>':''}
    <div class="section-title"><h2>命令行与 AI 接入</h2></div>
    <p>无需修改 PATH。在 ${terminal()} 中列出已授权的软件：</p>
    ${code(cli()+' apps list')}
    <p>支持 MCP 标准输入输出的客户端，可按其配置格式添加下列服务。只公开已授权动作，刷新工具列表后生效。</p>
    ${code(JSON.stringify(config,null,2),'复制 MCP 配置')}
    <div class="section-title"><h2>本地数据</h2></div>
    ${code(data.home,'复制目录')}
    <p class="hint">everythingcli ${esc(data.version)} · 不内置模型，不运行网络服务。只把命令权限交给可信的客户端。</p>`;
}
handles.settings=()=>go('settings');
async function savePrefs(update){
    const prefs={...data.prefs,...update};
    await ask('preferences',{prefs});data.prefs=prefs;theme();draw(false);
}
handles.theme=el=>savePrefs({theme:el.dataset.key});
document.addEventListener('change',ev=>{
    const id=ev.target.id;
    if(id==='solid'||id==='reduceMotion')safe(()=>savePrefs({[id]:ev.target.checked}));
});
function helpPage(){
    return heading('帮助',btn('settings','连接设置','link','tonal'))+`
    <div class="prose help">
        <h2>从一个图形软件开始</h2>
        <ol>
            <li><b>选中入口。</b> 指定文件夹或拖入 ${appKind()}。everythingcli 只查看文件信息，主程序由你确认。</li>
            <li><b>决定授权。</b> 只勾选需要开放的动作。命令标识用于外部调用，可以和软件显示名称不同。</li>
            <li><b>示范一次。</b> 打开目标软件。选择填写框、按钮和结果控件，明确哪些参数可以替换。试运行并检查结果后再授权。</li>
            <li><b>换参数复用。</b> 保持对应窗口已打开，在动作库选择「查看命令」，复制到 ${terminal()} 或交给能运行本地工具的 AI。</li>
        </ol>
        ${data.example?btn('example','使用 LabelDesk 示例','image','tonal'):''}
        <h2>常见问题</h2>
        <details><summary>为什么只看得到启动，没有更多命令？</summary><p>扫描不能推断软件的全部功能。可尝试示范新动作；如果软件没有提供可定位的标准控件，需要专用适配。${mac()?'首次读取或操作窗口时，需要在 Mac 系统设置的“隐私与安全性 → 辅助功能”中授权实际调用者。':'对于 7-Zip，请选择 7z.exe 并设置压缩包读取目录。'}</p></details>
        <details><summary>找不到窗口或控件时怎么办？</summary><p>先还原窗口，等待界面完全加载。确认只打开一个对应实例，软件与 everythingcli 权限级别一致。请勿录入密码。不同版本或当前页面不同都可能导致无法匹配。</p></details>
        <details><summary>如何与外部 AI 连接？</summary><p>在设置中复制 ${terminal()} 命令或 MCP 配置。普通聊天窗口不会自动获得电脑权限。AI 客户端对传给它的内容和模型用量自行负责。</p></details>
        <details><summary>撤销和更新软件</summary><p>前往软件库 → 软件详情，修改基本权限或删除单个动作。软件更新后先导出需要保留的流程，再撤销接入、选择新入口、导入并重新验证。</p></details>
        <details><summary>哪些数据保存在本地？</summary><p>软件路径、指纹、动作定义、已授权目录和最近的调用摘要。动作定义可能包含用于识别按钮的名称。everythingcli 不保存试运行参数，目标应用和外部终端可能另有历史记录。</p></details>
        <details><summary>关于 everythingcli</summary><p>版本 ${esc(data.version)} · ${mac()?'macOS':'Windows'} 桌面应用。图标使用 Google Material Symbols Rounded，Apache License 2.0，许可文件随应用提供。</p></details>
    </div>`;
}
handles.help=()=>go('help');
