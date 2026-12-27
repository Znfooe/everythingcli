const opNames={text:'填写文字',input:'填写输入文件路径',output:'填写输出文件路径',click:'点击或选中',read:'读取当前值',changed:'等待结果变化'};
const controlKinds={Button:'按钮',Edit:'输入框',ComboBox:'组合框',Text:'文字',MenuItem:'菜单项',Tab:'标签页',Link:'链接',ListItem:'列表项',Radio:'选项',TreeItem:'树节点',CheckBox:'复选框',Document:'文档',Custom:'自定义'};
function matchesExample(app){
    return app.path===data.example;
}
function labelFor(step){
    return editor?.controls.find(c=>c.target.id===step.target.id&&c.target.name===step.target.name&&c.target.class===step.target.class&&c.target.kind===step.target.kind)?.label
        || step.target.name || `${step.target.kind} · ${step.target.id}`;
}
function stepsList(steps,editable){
    return steps.map((step,i)=>{
        const label=cleanLabel(labelFor(step));
        return `<div class="step"><span class="ordinal">${i+1}</span>
        <span class="stack"><b>${opNames[step.op]}${step.param?' · --'+esc(step.param):''}</b>
        <small title="${esc(label)}">${esc(label)}</small></span>
        ${editable?`<div class="compact tools">
            ${ib('stepUp','上移','keyboard-arrow-up',`data-i="${i}" ${!i?'disabled':''}`)}
            ${ib('stepDown','下移','keyboard-arrow-down',`data-i="${i}" ${i===steps.length-1?'disabled':''}`)}
            ${ib('stepDelete','删除步骤','close',`data-i="${i}"`)}
        </div>`:''}</div>`;
    }).join('');
}
function controlsList(){
    if(editor.problem)return `<div class="pane-note">${icon('info')}<b>暂时无法读取控件</b>
        <p>${esc(editor.problem)}</p>${btn('readControls','重新读取','refresh','tonal')}</div>`;
    if(!editor.controls.length)return `<div class="pane-note">${icon('touch-app')}
        <b>${editor.loaded?'未找到可定位的控件':'打开软件，显示要示范的窗口'}</b>
        <p>${editor.loaded?'请等待页面加载或切换窗口后重试。如果软件未提供可访问控件，需要专用适配。':'点下方按钮读取这个软件的窗口。不会监听全局键盘，也不会记录输入框中的值。'}</p>
        ${btn('readControls',editor.loaded?'重新读取':'读取窗口控件','visibility','tonal')}</div>`;
    const q=editor.query.toLowerCase();
    const controls=editor.controls.map((c,i)=>({c,i})).filter(({c})=>{
        if(editor.onlyActive&&!c.writable&&!c.clickable)return false;
        return `${c.label} ${c.target.kind} ${c.target.id} ${controlKinds[c.target.kind]}`.toLowerCase().includes(q);
    });
    if(!controls.length)return '<div class="pane-note">没有匹配的控件。试试清除筛选，或取消“仅可操作”。</div>';
    return controls.map(({c,i})=>`<button type="button" class="control" data-do="addControl" data-i="${i}" ${!c.unique?'disabled':''}
        title="${esc(c.unique?(c.target.id?'ID: '+c.target.id:c.label):'有多个同名控件，无法唯一定位。')}">
        ${icon(c.writable?'edit':c.clickable?'touch-app':'visibility')}
        <span class="stack"><b>${esc(cleanLabel(c.label))}</b>
        <small>${esc(controlKinds[c.target.kind]||c.target.kind)}${c.target.id?' · '+esc(c.target.id):''}${!c.unique?' · 无法唯一定位':''}</small></span>
        ${icon('add')}</button>`).join('');
}
function teachPage(){
    const ed=editor,a=appBy(ed.id);
    const has=op=>ed.steps.some(s=>s.op===op);
    return heading('示范动作',`${a.launch?btn('launchEditor','启动目标软件','play-arrow','text'):''}${btn('testDraft','试运行','play-arrow','primary',!ed.steps.length?'disabled':'')}`,'backDetail')+
        `<p class="intro"><b>${esc(a.name)}</b> · 在左侧选择控件，按操作顺序添加步骤。只有试运行时才会实际执行。</p>
        ${matchesExample(a)?`<div class="demo-hint">${icon('image')}<span>${ed.steps.length?'选好输出目录后，点“试运行”预览导出的标签。':'请只打开一个 LabelDesk 窗口，再载入三步示范。'}</span>${btn('template','载入示范','bolt','text')}</div>`:''}
        <div class="teacher">
            <div class="inspect-pane">
            <div class="pane-title"><h2>窗口控件</h2><div class="tools compact">${ib('readControls','读取窗口控件','refresh')}${btn('capture','指向获取','mouse','tonal small-btn')}</div></div>
            ${ed.controls.length?`<div class="filters"><label class="search">${icon('search')}<input type="search" id="controls-search" value="${esc(ed.query)}" placeholder="筛选控件" aria-label="筛选控件"></label>
            <label class="check"><input type="checkbox" id="only-active" ${ed.onlyActive?'checked':''}>仅可操作</label></div>`:''}
            <div id="control-results">${controlsList()}</div>
            </div>
            <div class="steps-pane">
                <div class="pair">
                    ${field('动作名称','flow-title',ed.title,'如：导出 PNG','maxlength="64"')}
                    ${field('命令名称','flow-name',ed.name,'如：export-png','maxlength="30"')}
                </div>
                <div class="pane-title"><b>执行顺序 · ${ed.steps.length} / 24</b>${ed.steps.length?btn('clearSteps','清空','','text'):''}</div>
                ${ed.steps.length?`<div class="step-list">${stepsList(ed.steps,true)}</div>`:
                `<div class="step-empty">尚未添加步骤。最后选择一个结果控件，或填写输出路径并点击导出按钮。</div>`}
                ${has('input')?`<div class="target-root"><b>允许读取的目录</b>${directoryLine(ed.readRoot,'setReadRoot')}</div>`:''}
                ${has('output')?`<div class="target-root"><div class="setting-line"><b>新建文件与格式</b>
                <select id="flow-format" aria-label="导出格式">${['png','pdf','txt'].map(f=>`<option value="${f}" ${ed.format===f?'selected':''}>${f.toUpperCase()}</option>`).join('')}</select></div>
                ${directoryLine(ed.writeRoot,'setWriteRoot')}</div>`:''}
                <div class="hint">命令预览</div><div class="code-box"><code id="flow-code">${esc(flowCode())}</code></div>
            </div>
        </div>
        <div class="page-end"><span>请勿为密码框或其他敏感字段创建动作。</span>${btn('backDetail','取消示范','','text')}</div>`;
}
function flowCode(){
    const args=[...new Set(editor.steps.filter(s=>['text','input','output'].includes(s.op)).map(s=>s.op==='output'?'out':s.op==='input'?'input':s.param))];
    return ['everythingcli',editor.id,editor.name||'<动作>',...args.map(n=>'--'+n+' <值>')].join(' ');
}
async function begin(id,flow){
    shut();
    current=id;
    editor={
        id,controls:[],steps:flow?structuredClone(flow.steps):[],title:flow?.title||'',name:flow?.name||'',
        readRoot:null,writeRoot:null,format:flow?.format||'png',query:'',onlyActive:false,loaded:false,problem:''
    };
    view='teach';draw();
}
handles.teach=()=>begin(current);
handles.playerTeach=async()=>{
    await begin(current);
    const draft=editor;
    await handles.readControls();
    if(editor!==draft||draft.problem)return;
    const matches=draft.controls.filter(c=>['Button','Tab','Link','Text'].includes(c.target.kind)
        && /^(首页|home)$/i.test(cleanLabel(c.label)));
    if(matches.length!==1||!matches[0].unique){
        message('没有唯一的首页控件。请返回首页，或从控件列表手动选择。');
        return;
    }
    const {title,name}=data.playerExample;
    Object.assign(draft,{title,name,steps:[{op:'read',target:matches[0].target}]});
    draw(false);
    message('只读草稿已载入。请在播放器首页试运行，核对结果后再授权。');
};
handles.backDetail=()=>go('detail',editor.id);
handles.importFlow=async()=>{
    const result=await ask('import',{},'等待选择动作草稿…');
    if(result.flow){
        await begin(current,result.flow);
        message('已导入未授权的草稿，请先核对每个步骤。');
    }
};
handles.editFlow=el=>{
    const {id,action}=el.dataset;
    const flow=appBy(id).flows[action];
    modal(flow.title,`<p>已验证的界面流程 · ${esc(id)} ${esc(action)}</p>
        <div class="step-list">${stepsList(flow.steps,false)}</div>
        <p class="hint">导出不含授权目录。控件名称可能包含界面文字，分享前请先核对。</p>
        ${btn('exportFlow','导出草稿','download','tonal',`data-id="${esc(id)}" data-action="${esc(action)}"`)}`,
        '复制为新动作',()=>begin(id,{...flow,name:'',title:flow.title+' 副本'}));
};
handles.exportFlow=async el=>{
    const {id,action}=el.dataset;
    const {path}=await ask('export',{id,action},'等待保存动作草稿…');
    if(path)message('已导出草稿');
};
handles.readControls=async()=>{
    try{
        const r=await ask('controls',{id:editor.id},'正在查找目标窗口中的控件…');
        editor.controls=r.controls;editor.problem='';editor.problemCode='';editor.loaded=true;editor.query='';
    }catch(e){
        editor.controls=[];editor.problem=e.message;editor.problemCode=e.code;
    }
    draw(false);
};
handles.launchEditor=async()=>{
    await ask('run',{id:editor.id,action:'launch',args:{}},'正在验证并启动…');
    message('请等界面就绪后读取窗口控件。');
};
function targetDialog(c){
    if(!c.unique)throw new Error('控件无法唯一定位。');
    const options=[];
    if(c.writable)options.push('text','input','output');
    if(c.clickable)options.push('click');
    options.push('read');
    if(editor.steps.length)options.push('changed');
    const textCount=editor.steps.filter(s=>s.op==='text').length;
    modal('添加步骤',`<div class="block-detail"><b>${esc(cleanLabel(c.label))}</b>
        <small>${esc(controlKinds[c.target.kind]||c.target.kind)} · ${esc(c.target.id||c.target.class||'按名称定位')}</small></div>
        <label class="field"><span>操作方式</span><select id="step-op">${options.map(op=>`<option value="${op}">${opNames[op]}</option>`).join('')}</select></label>
        <div id="text-name" ${!c.writable?'hidden':''}>${field('由调用方填写的参数名','step-arg',textCount?'text'+(textCount+1):'text','text','maxlength="32"')}</div>
        <p id="op-help" class="hint"></p>`,'添加步骤',()=>{
            if(editor.steps.length>=24)throw new Error('每个动作最多 24 步。');
            const op=$('#step-op').value,param=op==='text'?$('#step-arg').value.trim():'';
            if(op==='text'&&!/^[a-z0-9][a-z0-9-]{0,31}$/.test(param))throw new Error('请使用小写英文、数字或短横线命名参数。');
            if(['input','output'].includes(op)&&editor.steps.some(s=>s.op===op))throw new Error('一个流程只允许一个输入路径和一个输出路径。');
            if(['input','output','text'].includes(op)&&editor.steps.some(s=>['text','input','output'].includes(s.op)&&JSON.stringify(s.target)===JSON.stringify(c.target)))throw new Error('这个输入框已经分配给了另一个参数。');
            editor.steps.push({op,param,target:c.target});
            if(editor.steps.length===1&&op==='read'&&!editor.name&&!editor.title){
                editor.name='read-value';editor.title=shorten('读取 '+cleanLabel(c.label),48);
            }
            shut();draw(false);
        });
    opHelp();
}
function opHelp(){
    const op=$('#step-op').value;
    $('#text-name').hidden=op!=='text';
    $('#op-help').textContent=({
        text:'用于普通文本，不要把文件路径或密码作为文本输入。',
        input:'输入文件必须已经存在，并位于授权目录中。',
        output:'执行时使用临时路径，验证成功后再保存到指定的新文件。',
        click:'使用控件公开的调用或选择操作，不按屏幕坐标点击。',
        read:'仅读取当前快照。作为最后一步，不保证其他操作已经完成。',
        changed:'开始前先读取这个控件。作为最后一步，最多等待 5 秒，只有内容发生变化才返回。'
    })[op];
}
handles.addControl=el=>targetDialog(editor.controls[Number(el.dataset.i)]);
handles.capture=async()=>{
    const context=editor;
    let seconds=3;
    modal('指向目标控件',`<p>请把鼠标移到目标软件的控件上，停留到倒计时结束。不会自动点击。</p><div class="countdown" id="seconds">3</div>`,'',null,{cancel:'取消'});
    const clock=$('#seconds');
    while(seconds>0){
        await new Promise(resolve=>setTimeout(resolve,1000));
        if(!dialog.open||context!==editor||!clock.isConnected)return;
        clock.textContent=String(--seconds);
    }
    const r=await ask('capture',{id:editor.id},'正在定位控件…');
    if(editor===context)targetDialog(r.control);
};
function changeStep(el,dir){
    const i=Number(el.dataset.i),next=i+dir;
    if(dir===0)editor.steps.splice(i,1);
    else if(next>=0&&next<editor.steps.length)[editor.steps[i],editor.steps[next]]=[editor.steps[next],editor.steps[i]];
    draw(false);
}
handles.stepUp=el=>changeStep(el,-1);
handles.stepDown=el=>changeStep(el,1);
handles.stepDelete=el=>changeStep(el,0);
handles.clearSteps=()=>modal('清空步骤','<p>将清除此草稿的步骤和目录设置，已授权动作不受影响。</p>','清空',()=>{
    shut();editor.steps=[];editor.readRoot=editor.writeRoot=null;draw(false);
});
handles.setReadRoot=async()=>{const p=await pick('folder',editor.readRoot);if(p){editor.readRoot=p;draw(false);}};
handles.setWriteRoot=async()=>{const p=await pick('folder',editor.writeRoot);if(p){editor.writeRoot=p;draw(false);}};
function loadExample(){
    const step=(id,op,param='')=>{
        const c=editor.controls.find(c=>c.target.id===id&&c.unique&&(op==='click'?c.clickable:c.writable));
        if(!c)throw new Error('没有匹配到 LabelDesk 控件。请确保仅打开一个编辑器窗口，再载入示范。');
        return {op,param,target:c.target};
    };
    const steps=[step('101','text','text'),step('102','output'),step('103','click')];
    Object.assign(editor,{title:'导出 PNG',name:'export-png',steps,format:'png',readRoot:null,writeRoot:null});
    draw(false);
    message('已载入三步示范。请选择输出目录，再试运行。');
}
handles.template=async()=>{
    const load=async()=>{shut();await handles.readControls();if(!editor.problem)loadExample();};
    if(editor.steps.length)modal('替换当前草稿','<p>要用示例步骤替换本页内容吗？</p>','载入示范',load);
    else await load();
};
handles.demoTeach=async()=>{
    await begin(current);
    await handles.template();
    if(editor.problemCode==='WINDOW_NOT_FOUND'&&appBy(editor.id).launch){
        modal('启动 LabelDesk？','<p>打开随附的标签编辑器，读取它的文字框、输出路径和导出按钮。此时不会生成文件。</p>',
            '启动并载入',async()=>{
                const ed=editor;
                await ask('run',{id:ed.id,action:'launch',args:{}},'正在启动编辑器…');
                shut();
                await new Promise(resolve=>setTimeout(resolve,450));
                if(editor===ed&&!dialog.open&&!ed.steps.length&&!working)await handles.template();
            });
    }
};
handles.testDraft=()=>{
    const ed=editor,has=op=>ed.steps.some(s=>s.op===op);
    if(!ed.title.trim()||!ed.name.trim())throw new Error('请填写动作名称和命令名称。');
    if(!/^[a-z0-9][a-z0-9-]{0,29}$/.test(ed.name.trim()))throw new Error('命令名限 1–30 位小写字母、数字或短横线。');
    if(has('input')&&!ed.readRoot)throw new Error('请选择允许读取文件的目录。');
    if(has('output')&&!ed.writeRoot)throw new Error('请选择允许新建文件的目录。');
    const plan={title:ed.title.trim(),name:ed.name.trim(),steps:ed.steps,readRoot:has('input')?ed.readRoot:null,
        writeRoot:has('output')?ed.writeRoot:null,format:has('output')?ed.format:''};
    const required={};
    for(const step of ed.steps){
        if(step.op==='input')required['--input']='existing-file';
        if(step.op==='text')required['--'+step.param]='string';
        if(step.op==='output')required['--out']='new-'+ed.format+'-path';
    }
    requestAction(ed.id,{...plan,required,type:'uia'},plan);
};
document.addEventListener('input',ev=>{
    if(!editor)return;
    const el=ev.target;
    if(el.id==='flow-title')editor.title=el.value;
    if(el.id==='flow-name'){editor.name=el.value;$('#flow-code').textContent=flowCode();}
    if(el.id==='controls-search'){editor.query=el.value;$('#control-results').innerHTML=controlsList();}
});
document.addEventListener('change',ev=>{
    if(!editor)return;
    const el=ev.target;
    if(el.id==='only-active'){editor.onlyActive=el.checked;$('#control-results').innerHTML=controlsList();}
    if(el.id==='flow-format')editor.format=el.value;
    if(el.id==='step-op')opHelp();
});
safe(bootstrap);
