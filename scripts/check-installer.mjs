// Guard NSIS source invariants before producing an installer. The sandbox
// round trip in qa/installer.ps1 is the separate runtime check.
import assert from 'node:assert/strict';
import {readFileSync,writeFileSync,mkdtempSync,existsSync} from 'node:fs';
import {execFileSync,spawnSync} from 'node:child_process';
import {tmpdir} from 'node:os';
import {join} from 'node:path';

const nsi=readFileSync(new URL('../packaging/windows.nsi',import.meta.url),'utf8').replace(/\r\n/g,'\n');
const payload=readFileSync(new URL('package.ps1',import.meta.url),'utf8');
const manifest=Array.from(payload.matchAll(/^\s+'([^']+)' = (?:Join-Path |\$copyright)/gm),m=>m[1]);
const install=Array.from(nsi.matchAll(/^\s+!insertmacro \$\{action\} "([^"]+)"/gm),m=>m[1].replaceAll('\\','/'));
assert(manifest.length>=3 && install.length>0);
assert.deepEqual(install.sort(),[...manifest,'SHA256SUMS.txt'].sort(),'Payload differs between ZIP and installer');
assert.doesNotMatch(nsi,/^\s*RMDir\s+\/r\b/im,'Never remove the whole destination recursively');
assert.doesNotMatch(nsi,/^\s*\$\{(?:If|AndIf|OrIf|LoopWhile)}.*(?:==|!=)\s+(?:0x[\da-f]+|-?\d+)\s*$/im,
    'LogicLib == and != compare strings. Use = or <> for integers, including attribute masks.');
assert.match(nsi,/RequestExecutionLevel user/i);
assert.match(nsi,/^!macro CheckDirectoryTree$/m);
assert.equal((nsi.match(/^\s*!insertmacro RequireMarker$/gm)||[]).length,2);
console.log('NSIS: exact '+install.length+'-file payload and directory policy checks passed.');

// Optional packaging preflight: compile JUST the directory predicate into
// an isolated unit executable. There is no installation or file creation by
// the probe. Use a temp root provided by scripts/env.ps1.
if (process.argv[2]==='--nsis') {
    assert.equal(process.platform,'win32');
    const root=mkdtempSync(join(tmpdir(),'nsis-guard-'));
    const script=join(root,'guard.nsi'), out=join(root,'guard.exe');
    const body=nsi.match(/^!macro CheckDirectoryTree$[\s\S]*?^!macroend$/m)?.[0];
    assert(body,'Missing CheckDirectoryTree predicate');
    const program=[
        'Unicode true','RequestExecutionLevel user','SilentInstall silent',
        'Name "Directory predicate unit"','OutFile "guard.exe"',
        '!include LogicLib.nsh','!include FileFunc.nsh',
        '!macro StopWith message status','SetErrorLevel 2','Quit','!macroend',
        body,'Section','!insertmacro CheckDirectoryTree','SetErrorLevel 0','SectionEnd',
    ];
    writeFileSync(script,program.join('\r\n')+'\r\n');
    const options={cwd:root,windowsHide:true,timeout:15000};
    execFileSync(process.argv[3]||'makensis.exe',['/V1','/WX','/INPUTCHARSET','UTF8',script],options);
    const fresh=join(root,'尚未创建','空 目录');
    for(const [path,status] of [[root,0],[fresh,0],[script,2],[join(script,'child'),2]]) {
        const result=spawnSync(out,['/S','/D='+path],{...options,windowsVerbatimArguments:true});
        if(result.error)throw result.error;
        assert.equal(result.status,status,'Unexpected result for '+path);
        assert(!existsSync(fresh),'Directory predicate must not create files');
    }
    console.log('Directory predicate: existing and absent folders allowed, files and file parents rejected.');
}
