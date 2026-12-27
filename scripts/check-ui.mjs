// Contract checks for the embedded, offline desktop page. No npm dependencies needed.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { Script } from 'node:vm';
const asset = name => readFileSync(new URL('../ui/' + name, import.meta.url), 'utf8');
const scripts = ['app','connect','library','teach'].map(n=>asset(n+'.js')).join('\n');
new Script(scripts);
const icons = asset('symbols.svg');
const names = new Set(Array.from(icons.matchAll(/id="i-([^"]+)"/g), m=>m[1]));
const handlers = new Set(Array.from(scripts.matchAll(/handles\.(\w+)\s*=/g), m=>m[1]));
for (const [,action] of scripts.matchAll(/(?:btn|ib)\('(\w+)'|data-do="(\w+)"/g)) {
    if (action) assert(handlers.has(action), 'Unbound action: '+action);
}
for (const [,id] of scripts.matchAll(/data-do="(\w+)"/g))assert(handlers.has(id),'Unbound action: '+id);
for (const [,name] of scripts.matchAll(/icon\('([a-z-]+)'/g))assert(names.has(name),'Unknown symbol: '+name);
for (const [,name] of scripts.matchAll(/(?:ib|btn|starter)\('[\w]+','[^']*','([a-z-]+)'/g))assert(names.has(name),'Unknown button symbol: '+name);
for (const [,name] of scripts.matchAll(/\['\w+','[^']+','([\w-]+)'\]/g)) {
    if (['system','light','dark'].includes(name))continue;
    if (['account-tree','history','grid-view','settings','help','add-box'].includes(name))assert(names.has(name+'-fill1'));
}
const html = asset('index.html').replace('@@CODE@@',scripts).replace('@@STYLE@@',asset('app.css')).replace('@@SYMBOLS@@',icons);
assert(!/<script[^>]+src\s*=|@import|<iframe|<img\s+src=["']http|<link\s+href=["']http/i.test(html));
assert(html.includes("connect-src 'none'") && !html.includes('@@'));
assert(Buffer.byteLength(html)<2*1024*1024);
console.log('Offline bundle:',Buffer.byteLength(html),'bytes,',handlers.size,'events,',names.size,'symbols.');
