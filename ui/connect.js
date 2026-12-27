const kinds={application:'主程序候选',archive:'命令行入口',update:'更新程序',installer:'安装程序',uninstall:'卸载程序',helper:'辅助程序',invalid:'无效文件'};
const sizeText=n=>n>=1048576?(n/1048576).toFixed(1)+' MB':(n/1024).toFixed(1)+' KB';
function initialConnect(){
    return `<div class="pick-zone">
        <div class="folder-art" aria-hidden="true"><span>${icon('folder-open')}</span><div>${icon('terminal')}</div></div>
        <h2>选择软件所在的文件夹</h2>
        <p>也可以将文件夹或 ${appKind()} 拖到窗口中。扫描时不会运行任何文件。</p>
        <div class="tools center">${btn('pickFolder','选择文件夹','folder-open','primary')}${btn('pickExe','选择 '+appKind(),'file-open','glass')}</div>
    </div>
    <div class="inline-path">
        <input type="text" aria-label="软件路径" id="scan-path" placeholder="粘贴文件夹或 ${appKind()} 的完整路径" spellcheck="false" autocomplete="off">
        ${btn('scanTyped','扫描','arrow-forward','tonal')}
    </div>
    ${data.example?`<div class="section-title"><h2>快速体验</h2></div>
    <button class="walkthrough" type="button" data-do="example">
        <span class="tile">${icon('image')}</span>
        <span class="stack"><b>LabelDesk 标签编辑器</b><small>用随附的图形软件，试着把导出 PNG 变成一条命令。</small></span>
        <span class="trail">使用示例 ${icon('chevron-right')}</span>
    </button>`:''}
    <div class="page-end"><span>${icon('verified-user')}配置保存在本机，不需要模型密钥。</span>${btn('help','了解接入方式','help','text')}</div>`;
}
function connectPage(){
    if(!scanData)return heading('接入软件')+initialConnect();
    const s=scanData,c=s.candidates[form.index];
    const info=`已找到 ${s.candidates.length} 个程序${s.skipped?`，跳过 ${s.skipped} 项`:''}，扫描时未运行任何文件`;
    const rows=s.candidates.map((item,n)=>{
        const reason=item.reasons.join(' · ');
        const checked=n===form.index;
        const desc=item.info.description||item.info.product||'无文件描述';
        const title=(item.info.version?item.info.version+' · ':'')+desc+(reason?' · '+reason:'');
        return `<tr class="${checked?'selected':''} ${!item.eligible?'excluded':''}">
            <td><label class="program" title="${esc(item.path)}">
                <input type="radio" name="candidate" value="${n}" ${checked?'checked':''} ${item.eligible?'':'disabled'} aria-label="${esc(item.name)}">
                <span>${esc(item.name)}</span>${s.recommended===n?'<em class="badge">推荐</em>':''}</label></td>
            <td title="${esc(title)}">${esc(desc)}</td>
            <td class="${checked?'green':''}">${s.recommended===n&&item.kind==='application'?'主程序':esc(kinds[item.kind])}</td>
            <td class="number">${sizeText(item.bytes)}</td>
        </tr>`;
    }).join('');
    return heading('接入软件',btn('resetScan','重新选择','arrow-back','text'))+`
        <div class="scan-bar">
            ${icon('folder-open')}<div class="stack"><strong title="${esc(s.root)}">${esc(s.root)}</strong><small>${info}</small></div>
            <div class="tools">${btn('rescan','重新扫描','refresh','glass')}${btn('pickFolder','更换目录','drive-file-move','glass')}</div>
        </div>
        ${s.truncated?'<p class="warning">扫描已达到上限，请选择更小的文件夹以获得完整结果。</p>':''}
        ${!rows?starter('没有找到 '+appKind(),'请确认选择的是软件安装目录，或直接指定应用程序文件。','pickExe','选择 '+appKind(),'file-open'):`<div class="section-title"><h2>选择主程序</h2>${btn('pickExe','指定其他 '+appKind(),'file-open','text')}</div>
        <div class="table-wrap candidates"><table><colgroup><col class="col-file"><col><col class="col-kind"><col class="col-size"></colgroup>
        <thead><tr><th>程序文件</th><th>文件描述</th><th>识别结果</th><th class="number">文件大小</th></tr></thead>
        <tbody>${rows}</tbody></table></div>
        ${!c?`<p class="hint">${s.candidates.some(x=>x.eligible)?'未找到唯一首选入口，请核对文件名并选择。':'未检测到可接入的主程序。安装、更新和卸载工具不能作为入口。'}</p>`:''}`}
        ${c?`<p class="chosen" title="${esc(c.path)}">${icon('info')}<span>${esc(c.path)}</span>${c.info.version?`<span>${esc(c.info.version)}</span>`:''}</p>
        <div class="section-title"><h2>授权动作</h2>
        ${btn('grantHelp','权限说明','shield','text')}</div>
        <div class="grant-box">
            <div class="slug"><label for="app-id">命令标识</label>
            <div class="slug-field"><span>everythingcli</span><input id="app-id" type="text" spellcheck="false" maxlength="32" value="${esc(form.id)}" aria-label="命令标识" autocomplete="off"></div></div>
            ${grantFields(c.archive,form)}
        </div>
        <p class="hint">没有原生 CLI？接入后可以在软件详情中示范界面动作。</p>
        <div class="page-end"><span>只在本机保存配置，不修改原软件。</span>
        <div class="tools">${btn('resetScan','取消','','text')}${btn('connect','确认接入','','primary')}</div></div>`:''}`;
}
function grantFields(archive,grant){
    return toggle('launch','启动软件','允许外部客户端启动此程序，不接受任意启动参数。',grant.launch,'play-arrow')
        +toggle('inspect','查看界面控件','允许外部客户端读取窗口内的控件名称，可能包含当前页面内容。',grant.inspect,'visibility')
        +(archive?toggle('archive','列出压缩包内容','只读授权目录内的压缩包，不解压。请确认这是可信的 7-Zip。',!!grant.archiveRoot,'folder-zip')+
          `<div id="archive-path" ${!grant.archiveRoot?'hidden':''}>${directoryLine(grant.archiveRoot,'archiveDir')}</div>`:'');
}
handles.grantHelp=()=>modal('权限说明',`<div class="prose"><h3>只登记可信的软件</h3><p>推荐来自文件名、目录和版本描述，并不证明软件的安全性。请核对完整路径。</p>
<h3>分开控制启动、查看和执行</h3><p>两个开关都关闭时也能接入。你可以自行打开软件，在本地示范并单独授权一个动作，不需要向外部客户端开放全部界面。</p>
<h3>授权可以撤销</h3><p>软件库中可以修改权限、移除动作或撤销整个接入。撤销不会删除原软件，也不能撤回已完成的操作。</p></div>`);
function chooseCandidate(n){
    const c=scanData.candidates[n];
    if(!c?.eligible)n=-1;
    const example=c?.path===data.example;
    form={index:n,id:example?'labels':c?.suggestedId||'',launch:!!c&&!c.archive,inspect:false,archiveRoot:null};
}
async function scan(raw){
    const path=raw.trim().replace(/^"(.+)"$/,'$1');
    if(!path)throw new Error('请先填写或选择一个本地路径。');
    const result=await ask('scan',{path},'正在读取本地程序信息…');
    scanData=result;
    let idx=result.recommended??-1;
    if(idx<0&&result.candidates.length===1&&result.candidates[0].eligible)idx=0;
    chooseCandidate(idx);view='connect';draw();
}
handles.scanTyped=()=>scan($('#scan-path').value);
handles.rescan=()=>scan(scanData.root);
handles.pickFolder=async()=>{const p=await pick('folder',scanData?.root);if(p)await scan(p);};
handles.pickExe=async()=>{const p=await pick('exe',scanData?.root);if(p)await scan(p);};
handles.resetScan=()=>{scanData=form=null;draw();};
handles.example=async()=>{
    const existing=data.apps.find(a=>a.path===data.example);
    if(existing){tabBefore='library';return go('detail',existing.id);}
    await scan(data.example);
};
let permissionDraft=null;
const grantData=()=>dialog.open?permissionDraft:form;
handles.archiveDir=async()=>{
    const g=grantData(),dir=await pick('folder',g.archiveRoot);
    if(dir){g.archiveRoot=dir;$('#archive-path').innerHTML=directoryLine(dir,'archiveDir');}
};
function readGrants(){
    const archive=$('#archive')?.checked;
    const archiveRoot=archive?grantData().archiveRoot:null;
    if(archive&&!archiveRoot)throw new Error('请先选择允许读取压缩包的目录。');
    return {launch:$('#launch').checked,inspect:$('#inspect').checked,archiveRoot};
}
handles.connect=async()=>{
    const item=scanData.candidates[form.index],id=$('#app-id').value.trim();
    if(!/^[a-z0-9][a-z0-9-]{0,31}$/.test(id)||id.endsWith('-'))throw new Error('命令标识限 1–32 位小写英文、数字或中间短横线。');
    await ask('add',{exe:item.path,id,...readGrants()},'正在核对程序并保存授权…');
    scanData=form=null;tabBefore='library';
    await go('detail',id);message('已接入，可查看命令或示范新动作。');
};
handles.permissions=()=>{
    const a=appBy(current);
    permissionDraft={...a};
    modal('管理权限',`<p class="intro">${esc(a.name)} · <code>${esc(a.id)}</code></p><div class="grant-box">${grantFields(a.archive,permissionDraft)}</div>
        <p class="hint">关闭「查看界面控件」不影响单独授权的动作。如需停止已授权动作，请在软件详情中移除。</p>`,'保存权限',async()=>{
        await ask('permissions',{id:current,...readGrants()},'正在验证已登记的程序…');
        shut();await sync();draw(false);message('权限已更新');
    });
};
document.addEventListener('change',event=>{
    const el=event.target;
    if(el.name==='candidate'){
        const table=$('.candidates'),y=table.scrollTop;
        chooseCandidate(Number(el.value));draw(false);$('.candidates').scrollTop=y;
        $('input[name=candidate]:checked')?.focus({preventScroll:true});
    }
    if(el.id==='archive'){
        $('#archive-path').hidden=!el.checked;
        if(el.checked&&!grantData().archiveRoot)safe(handles.archiveDir);
    }
    if(!dialog.open&&form&&(el.id==='launch'||el.id==='inspect'))form[el.id]=el.checked;
});
document.addEventListener('input',event=>{
    if(event.target.id==='app-id'&&form)form.id=event.target.value;
});
