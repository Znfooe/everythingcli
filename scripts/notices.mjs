// Build a single redistributable license index from the pinned dependency
// graphs, not every optional package or target in Cargo.lock.
import { execFileSync } from 'node:child_process';
import { readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import assert from 'node:assert/strict';

process.chdir(fileURLToPath(new URL('..',import.meta.url)));
const targets=['x86_64-pc-windows-msvc','aarch64-apple-darwin','x86_64-apple-darwin'];
const cargo=(...args)=>execFileSync('cargo',args,{encoding:'utf8',maxBuffer:64*1024*1024});
const graph=new Set(), crates=new Map();
for (const target of targets) {
    for (const line of cargo('tree','--locked','--target',target,'--prefix','none',
            '--format','{p}','-e','normal,build').split(/\r?\n/)) {
        const m=/^([a-zA-Z0-9_+.-]+) v([^ ]+)/.exec(line);
        if (m && m[1]!=='everythingcli') graph.add(m[1]+' '+m[2]);
    }
    const metadata=JSON.parse(cargo('metadata','--locked','--format-version','1','--filter-platform',target));
    for (const item of metadata.packages) {
        if (!item.source) continue;
        const key=item.name+' '+item.version;
        if (!graph.has(key) || crates.has(key)) continue;
        const root=dirname(item.manifest_path);
        let files=readdirSync(root,{withFileTypes:true})
            .filter(f=>f.isFile() && /^(unlicense|licen[sc]e|copying|notice|copyright)([._-]|$)/i.test(f.name))
            .map(f=>f.name).sort();
        if (item.license_file && !files.includes(item.license_file)) files.push(item.license_file);
        crates.set(key,{root,files,license:item.license,repository:item.repository});
    }
}
assert.equal(graph.size,crates.size,'Incomplete target metadata');

const licenses=new Map();
function read(path) {
    const value=readFileSync(path,'utf8').replace(/^\uFEFF/,'').replace(/\r\n?/g,'\n').trimEnd();
    assert(value && !value.includes('\uFFFD'), 'Notices must be UTF-8: '+path);
    return value.replace(/[ \t]+$/gm,'');
}
const vendor=(name)=>read(join('packaging','licenses',name+'.txt'));
const groups=[
    'everythingcli — Third-party notices',
    'The MIT license of everythingcli applies to our own code, not to third-party components.',
    'This combined index covers Windows x64, macOS Intel and Apple silicon, including build dependencies.',
    'Licenses below are supplied by their respective projects. Identical license texts are printed once.',
    '',
    'Google Material Symbols Rounded — Apache-2.0; see Material-Symbols-LICENSE.txt.',
    'https://github.com/google/material-design-icons (SVG symbol IDs and coloring adapted).',
    '',
    'Rust standard library, Copyright The Rust Project Developers, MIT OR Apache-2.0.',
    'https://github.com/rust-lang/rust/tree/master/library | https://doc.rust-lang.org/std/',
    'See also the Rust standard library copyright file shipped with the corresponding toolchain.',
    '',
    'Windows installer: NSIS 3.11 (zlib compression only). https://nsis.sourceforge.io/',
    vendor('NSIS-zlib'),'',
    'Windows: Microsoft.Web.WebView2 SDK 1.0.3800.47, static x64 loader only.',
    'https://www.nuget.org/packages/Microsoft.Web.WebView2/1.0.3800.47',
    'Loader library SHA-256: 89C6B872783B8F6C3CEDBFF618ADB42082D455C615453AE10CFC753F1E8F25D8',
    vendor('WebView2-LICENSE'),vendor('WebView2-NOTICE'),'',
    'License supplements (workspace files omitted from some crate archives):',
    'https://github.com/wravery/webview2-rs/blob/edc2caf886175ccaebe86078c9cfe1ae2a187328/LICENSE',
    'https://github.com/madsmtm/objc2/blob/d7d2fa23ceaa5e6096c923b081040e5d81b3b9df/LICENSE.md (MIT selected)',
    '',
    'Source for unmodified MPL-2.0 component option-ext 0.2.0:',
    'https://crates.io/api/v1/crates/option-ext/0.2.0/download',
    'https://github.com/soc/option-ext/tree/272f22fc9ea1ac6b08f01704af52c4ac338df4e2',
    '',
    'Crates, exact source versions, declared licenses, license text numbers:',
];
function number(text) {
    if(!licenses.has(text)) licenses.set(text,licenses.size+1);
    return '#'+licenses.get(text);
}
for (const key of [...graph].sort()) {
    const {root,files,license,repository}=crates.get(key);
    const texts=files.map(f=>read(join(root,f)));
    if(!texts.length && repository==='https://github.com/wravery/webview2-rs') texts.push(vendor('webview2-rs'));
    if(!texts.length && repository==='https://github.com/madsmtm/objc2') texts.push(vendor('objc2'),vendor('objc2-MIT'));
    assert(texts.length && license,key+' missing license');
    const [name,version]=key.split(' ');
    groups.push(key+' | '+license+' | '+texts.map(number).join(', ')+' | https://crates.io/crates/'+name+'/'+version);
}
for (const [body,index] of licenses) groups.push('', '================ LICENSE TEXT #'+index+' ================','',body);
const output=groups.join('\n')+'\n';
const file='THIRD_PARTY_NOTICES.txt';
if (process.argv.includes('--check')) {
    assert(read(file)===output.trimEnd(),'Notices are out of date. Run: node scripts/notices.mjs');
} else writeFileSync(file,output);
console.log('Third-party notices: '+graph.size+' crates, '+licenses.size+' unique texts, '+targets.length+' targets.');
