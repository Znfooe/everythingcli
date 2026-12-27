// Isolate view functions and the confirmation state machine. No real process,
// clipboard, WebView, app window or file picker is invoked by these unit tests.
import {test} from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {createContext, runInContext} from 'node:vm';
import {setImmediate as nextTick} from 'node:timers/promises';

const read = file => readFileSync(new URL('../' + file,import.meta.url),'utf8');
const js = ['app','connect','library','teach'].map(f=>read('ui/'+f+'.js')).join('\n');
const example = JSON.parse(read('examples/read-nav.json'));
class Mount {
    open=false;
    dataset={};
    children=[];
    classList={toggle(){}};
    addEventListener(){}
    querySelector(){return null;}
    querySelectorAll(){return [];}
    append(){}
    showModal(){this.open=true;}
    close(){this.open=false;}
}
async function renderer(extra={}, respond=()=>({})) {
    const nodes = Object.fromEntries(['main','nav','modal','toasts','wait'].map(id=>['#'+id,new Mount()]));
    const document = Object.assign(new Mount(),{
        body:new Mount(),documentElement:new Mount(),querySelector:s=>nodes[s]||null
    });
    const requests=[];
    const fixture={ok:true,apps:[],prefs:{},history:[],home:'E:\\Test\\data',
        cli:"E:\\It's local\\everythingcli.exe",example:'E:\\Test\\examples\\LabelDesk.exe',
        playerExample:example,version:'0.2.0',...extra};
    const window={ipc:{postMessage(raw){
        const {request,ticket}=JSON.parse(raw);
        requests.push(request);
        const result=request.type==='snapshot'?fixture:{ok:true,...respond(request)};
        queueMicrotask(()=>window.receive({ticket,result:structuredClone(result)}));
    }}};
    const context=createContext({document,window,TextEncoder,structuredClone,matchMedia:()=>new Mount(),
        // Disable UI animations/timeouts; the fake always responds in a microtask.
        setTimeout:()=>1,clearTimeout(){}});
    const run=src=>runInContext(src,context);
    run(js);
    await nextTick();
    const sent=()=>requests.map(r=>r.type);
    return {run,nodes,sent,requests};
}
const labels={id:'labels',name:'LabelDesk',path:'E:\\Test\\examples\\LabelDesk.exe',available:true,
    actions:[],flows:{},launch:true,inspect:false};
const player={...labels,id:'music',name:'MusicPlayer',path:'E:\\music\\MusicPlayer.exe',version:'1.0'};

test('empty home only asks for a snapshot and does not start a demo',async()=>{
    const {nodes,sent}=await renderer();
    assert.match(nodes['#main'].innerHTML,/选择软件所在的文件夹/);
    assert.match(nodes['#main'].innerHTML,/使用示例/);
    assert.deepEqual(sent(),['snapshot']);
});
test('Mac uses app bundles, POSIX shell quoting, and a real CLI next to the desktop binary',async()=>{
    const {run,nodes}=await renderer({platform:'macos',cli:"/Applications/It's here/everythingcli.app/Contents/MacOS/everythingcli"});
    assert.match(nodes['#main'].innerHTML,/\.app/);
    assert.doesNotMatch(nodes['#main'].innerHTML,/\bEXE\b/);
    assert.equal(run("pathJoin('/Users/test','hello.png')"),'/Users/test/hello.png');
    assert.equal(run('cli()'),"'/Applications/It'\\''s here/everythingcli.app/Contents/MacOS/everythingcli' --json");
    assert.doesNotMatch(run('settingsPage()+helpPage()'),/PowerShell|Windows 桌面/);
});
test('scan escapes captions; no implicit inspect or registration', async()=>{
    const {run,nodes,sent}=await renderer({},r=>r.type==='scan'?{root:'E:\\Demo',recommended:0,
        candidates:[{name:'LabelDesk.exe',path:labels.path,eligible:true,bytes:256,kind:'application',
            info:{description:'<svg onload="bad">'},reasons:[]}]}:{});
    await run("scan('E:\\\\Demo')");
    const html=nodes['#main'].innerHTML;
    assert.match(html,/&lt;svg onload=/);
    assert.doesNotMatch(html,/<svg onload/);
    assert.equal(run('form.id'),'labels');
    assert.equal(run('form.inspect'),false);
    assert.equal(run('form.launch'),true);
    assert.deepEqual(sent(),['snapshot','scan']);
});
test('PowerShell sample quotes both paths and user values independently',async()=>{
    const {run}=await renderer();
    const def={name:'export-png',required:{'--text':'string','--out':'new-png-path'},writeRoot:'E:\\Print'};
    const params={text:"A ' B; $x",out:'E:\\Print\\汉字.png'};
    assert.equal(run('commandLine("labels",'+JSON.stringify(def)+','+JSON.stringify(params)+')'),
        "& 'E:\\It''s local\\everythingcli.exe' --json labels export-png --text 'A '' B; $x' --out 'E:\\Print\\汉字.png'");
    assert.match(run('inputFields('+JSON.stringify(def)+',true)'),/everythingcli-\d+\.png/);
    assert.match(run("outcome({value:'</pre><script>'})"),/&lt;\/pre&gt;&lt;script&gt;/);
});
const home={label:'首页',unique:true,clickable:true,target:{id:'home-tab',kind:'Button',name:'首页',class:'Button'}};
const controls=r=>r.type==='controls'?{controls:[home]}:{};
test('read-only home template requires exactly one visible unique control',async()=>{
    for (const list of [[],[home,home],[{...home,unique:false}],[{...home,label:'Settings'}]]) {
        const {run,sent}=await renderer({apps:[player]},()=>({controls:list}));
        await run("current='music';handles.playerTeach()");
        assert.equal(run('editor.steps.length'),0);
        assert.deepEqual(sent(),['snapshot','controls']);
    }
});
test('read-only template does not imply a grant, launch or auto-publication', async()=>{
    const {run,nodes,sent}=await renderer({apps:[player]},r=>r.type==='trial'?{action:'read-nav',value:'首页'}:controls(r));
    run("current='music';view='detail';draw()");
    assert.match(nodes['#main'].innerHTML,/载入只读示范/);
    await run('handles.playerTeach()');
    assert.equal(run('editor.steps.length'),1);
    assert.equal(run('editor.steps[0].op'),'read');
    assert.equal(run('editor.steps[0].target.id'),'home-tab');
    run('handles.testDraft()');
    assert.deepEqual(sent(),['snapshot','controls']);
    await run('handles.submit()');
    assert.deepEqual(sent(),['snapshot','controls','trial']);
    assert.match(nodes['#modal'].innerHTML,/确认并授权/);
    run('handles.close()');
    assert.deepEqual(sent(),['snapshot','controls','trial']);
    run("data.apps[0].flows['read-nav']={}");
    assert.doesNotMatch(run('detailPage()'),/载入只读示范/);
});
test('submitting a preview publishes the already tested plan, not a second draft',async()=>{
    const {run,requests,sent}=await renderer({apps:[player]},controls);
    await run("current='music';handles.playerTeach()");
    run('handles.testDraft()');
    await run('handles.submit()');
    assert.equal(requests.at(-1).flow.steps[0].op,'read');
    await run('handles.submit()');
    assert.deepEqual(sent(),['snapshot','controls','trial','publish','discard','snapshot']);
    assert.deepEqual(requests[3],{type:'publish'});
});
test('the launch prompt is only available when the example has launch permission',async()=>{
    for (const launch of [false,true]){
        const {run,nodes,sent}=await renderer({apps:[{...labels,launch}]},
            ()=>({ok:false,error:{code:'WINDOW_NOT_FOUND',message:'请先打开窗口'}}));
        await run("current='labels';handles.demoTeach()");
        assert.equal(nodes['#modal'].open,launch);
        assert.deepEqual(sent(),['snapshot','controls']);
    }
});
test('control choices and rendered result text do not inject markup',async()=>{
    const {run}=await renderer({apps:[labels]});
    await run("begin('labels')");
    const controls=['101','102','103'].map((id,i)=>({label:'<b> & 可见文字',target:{id,kind:i===2?'Button':'Edit'},
        unique:true,writable:i!==2,clickable:i===2}));
    run('editor.controls='+JSON.stringify(controls)+'; loadExample()');
    assert.equal(run('flowCode()'),'everythingcli labels export-png --text <值> --out <值>');
    assert.match(run('controlsList()'),/&lt;b&gt; &amp; 可见文字/);
    run('editor.controls[0].unique=false');
    assert.throws(()=>run('loadExample()'),/没有匹配到/);
});
