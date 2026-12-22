// Exercises the compiled executable through WebView2 and Windows UI Automation.
// Use disposable files. Never drive an already running user instance.
import {chromium} from 'playwright';
import {AxeBuilder} from '@axe-core/playwright';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import os from 'node:os';
import {spawn,execFileSync} from 'node:child_process';
import {randomUUID} from 'node:crypto';
import {setTimeout as sleep} from 'node:timers/promises';
import {createServer} from 'node:net';
import {once} from 'node:events';

const exe=path.resolve(process.argv[2]||'src-tauri/target/release/warraq.exe');
assert.equal(process.platform,'win32');
assert(fs.existsSync(exe));
function powershell(script){
  return execFileSync('powershell.exe',['-NoProfile','-Command',script],{encoding:'utf8',windowsHide:true}).trim();
}
assert.equal(powershell('(Get-Process warraq -ErrorAction SilentlyContinue | Measure-Object).Count'),'0','Close Warraq before running native tests');
const tmp=fs.mkdtempSync(path.join(os.tmpdir(),'warraq-native-'));
const profile=randomUUID();
const project=path.join(tmp,'وثيقة test.warraq');
const sample=path.join(tmp,'البيانات.CSV');
const sheet=path.join(tmp,'الميزانية.daftar.json');
fs.writeFileSync(sample,'Name,Value\nTest,42');
const text='Warraq · وثيقة عربية';
let proc,browser,p;
const errors=[];
const portServer=createServer().listen(0,'127.0.0.1');
await once(portServer,'listening');
const port=portServer.address().port;
portServer.close();
const env={...process.env,WARRAQ_TEST_PROFILE:profile,WEBVIEW2_USER_DATA_FOLDER:path.join(tmp,'webview'),
  WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS:'--remote-debugging-port='+port};
async function launch(files=[]){
  const start=Date.now();
  proc=spawn(exe,files,{env,windowsHide:true,stdio:'ignore'});
  const endpoint='http://127.0.0.1:'+port;
  for(let i=0;i<150;i++){
    if(proc.exitCode!==null)throw Error('Exited before WebView loaded: '+proc.exitCode);
    try{if((await (await fetch(endpoint+'/json/list')).json()).some(t=>t.type==='page'))break;}catch{}
    await sleep(100);
  }
  browser=await chromium.connectOverCDP(endpoint);
  const context=browser.contexts()[0];
  p=context.pages()[0]||await context.waitForEvent('page');
  p.setDefaultTimeout(12000);
  p.on('pageerror',e=>errors.push(e.message));
  p.on('console',m=>{if(m.type()==='error')errors.push(m.text().slice(0,200));});
  p.on('request',r=>{if(/^https?:/.test(r.url())&&!/^https?:\/\/(tauri|ipc)\.localhost\//.test(r.url()))errors.push('external request');});
  await p.waitForSelector('#bar button');
  await p.waitForFunction(()=>performance.getEntriesByName('first-contentful-paint').length);
  console.log('process start to FCP (ms)',await p.evaluate(t=>Math.round(performance.timeOrigin+performance.getEntriesByName('first-contentful-paint')[0].startTime-t),start));
  await context.setOffline(true);
}
async function stop(crash=false){
  const exited=once(proc,'exit');
  if(crash)proc.kill();
  else await p.evaluate(()=>window.__TAURI__.window.getCurrentWindow().close()).catch(()=>{});
  await Promise.race([exited,sleep(6500,null,{ref:false}).then(()=>{throw Error('Window did not close');})]);
  await browser.close();
  await sleep(700);
}
const library=()=>p.evaluate(()=>window.__TAURI__.core.invoke('library'));
async function chooseTarget(target){
  await p.locator('#panel .primary').click();
  execFileSync('powershell.exe',['-NoProfile','-ExecutionPolicy','Bypass','-File','tests/tools/save-dialog.ps1','-AppId',String(proc.pid),'-Target',target],{windowsHide:true,timeout:18000});
  for(let i=0;i<60&&!fs.existsSync(target);i++)await sleep(100);
  assert(fs.existsSync(target),'Native save failed');
}
const home=()=>p.locator('#bar>button').first().click();
const tab=i=>p.locator('.tab').nth(i).locator('button').first();
const content=()=>p.frameLocator('iframe:not(.inactive)').locator('.sheet[contenteditable=true]');
async function type(value){
  await content().click();
  await p.keyboard.press('Control+End');
  await p.keyboard.insertText(value);
  await p.waitForFunction(()=>document.querySelector('.tab.current').textContent.includes('•'));
}
async function tool(i){
  await home();await p.locator('.tool').nth(i).click();
  await p.locator('#status button').last().waitFor();
  assert(await p.locator('iframe:not(.inactive)').count());
}
try {
  console.log('Test files',tmp);
  await launch();
  await sleep(500);
  console.log('idle working sets (bytes)',powershell(`$all=Get-CimInstance Win32_Process; $ids=@(${proc.pid}); 1..4 | ForEach-Object {$ids+=@($all | Where-Object {$_.ParentProcessId -in $ids} | Select-Object -ExpandProperty ProcessId)}; $all | Where-Object {$_.ProcessId -in $ids} | Select-Object Name,WorkingSetSize | ConvertTo-Json -Compress`));
  await p.screenshot({path:path.join(tmp,'home.png'),scale:'css'});
  const audit=await new AxeBuilder({page:p}).setLegacyMode(true).analyze();
  assert.deepEqual(audit.violations.map(v=>v.id),[]);
  const session=await p.context().newCDPSession(p);
  for(const [width,deviceScaleFactor] of [[320,1],[360,1.25],[768,1.5],[1280,1.75],[1280,2]]){
    await session.send('Emulation.setDeviceMetricsOverride',{width,height:768,deviceScaleFactor,mobile:false});
    await p.waitForFunction(w=>innerWidth===w,width);
    assert(await p.evaluate(()=>['home','bar','status'].every(id=>{
      const panel=document.getElementById(id);
      return panel.scrollWidth<=panel.clientWidth;
    })));
  }
  await session.send('Emulation.clearDeviceMetricsOverride');
  await p.keyboard.press('Control+,');
  await p.locator('#panel select').last().selectOption('5');
  await p.keyboard.press('Escape');
  await tool(2);
  await type(text);
  await p.keyboard.press('Control+s');
  await chooseTarget(project);
  await p.getByText('Saved',{exact:true}).waitFor();
  const bytes=fs.readFileSync(project);
  await type(' update');
  await p.keyboard.press('Control+s');
  await p.getByText('Saved',{exact:true}).waitFor();
  assert(!bytes.equals(fs.readFileSync(project)));
  await p.keyboard.press('Control+w');
  await p.waitForSelector('.tab',{state:'detached'});
  await p.keyboard.press('Control+Shift+t');
  await p.locator('#status button').last().waitFor();
  await content().waitFor();
  assert((await content().innerText()).includes(text+' update'));
  await p.locator('#status button').last().click();
  const output=path.join(tmp,'roundtrip.docx');
  await chooseTarget(output);
  assert.equal(fs.readFileSync(output).subarray(0,2).toString(),'PK');
  console.log('PASS native save, direct update, reopen and DOCX export');
  await stop();
  await launch();
  await content().filter({hasText:'update'}).waitFor();
  console.log('PASS saved workspace restores after normal exit');
  for(const i of [0,1,3])await tool(i);
  assert.equal(await p.locator('.tab').count(),4);
  const grid=p.frames().find(f=>f.url().includes('/sheets/'));
  fs.writeFileSync(sheet,await grid.evaluate(async()=>{
    const {toJSON}=await import('/sheets/js/engine/serialize.js');
    return JSON.stringify({app:'daftar',version:1,data:toJSON(daftar.doc)});
  }));
  const slides=p.frames().find(f=>f.url().includes('/minbar/'));
  await slides.evaluate(()=>{const ed=minbar.ed; for(let i=0;i<20;i++)ed.addSlide('blank'); ed.goSlide(0);});
  for(let i=0;i<12;i++){
    await slides.locator('.film-list > li .tframe').nth(i%3).click();
    assert.equal(await slides.evaluate(()=>minbar.ed.cur),i%3);
  }
  await slides.locator('.film-list > li .tframe').nth(1).click();
  await p.keyboard.press('Shift+F5');
  await slides.locator('.present').waitFor();
  await sleep(500);
  assert(await p.evaluate(()=>window.__TAURI__.window.getCurrentWindow().isFullscreen()));
  await p.keyboard.press('Escape');
  await slides.locator('.present').waitFor({state:'detached'});
  await sleep(350);
  assert(!await p.evaluate(()=>window.__TAURI__.window.getCurrentWindow().isFullscreen()));
  await tab(0).click();
  const timings=[];
  for(let i=0;i<20;i++){
    const time=performance.now();
    await p.keyboard.press('Control+Tab');
    timings.push(performance.now()-time);
  }
  console.log('Ctrl+Tab dispatch median ms',timings.sort((a,b)=>a-b)[10]);
  assert((await content().innerText()).includes(text));
  const next=p.context().waitForEvent('page',{timeout:12000});
  await p.evaluate(()=>window.__TAURI__.core.invoke('new_window',{}));
  const secondary=await next;
  await secondary.waitForSelector('#bar button');
  await secondary.evaluate(()=>window.__TAURI__.window.getCurrentWindow().close()).catch(()=>{});
  await type(' crash');
  for(let i=0;i<35 && (await library()).drafts.length<2;i++)await sleep(400);
  const pending=await library();
  console.log('Drafts before forced termination',pending.drafts.length,await p.locator('body').innerText());
  assert(pending.drafts.length>=2);
  console.log('PASS all four tabs, slide selection, second window and checkpoints');
  await stop(true);
  await launch();
  const drafts=await library();
  assert(drafts.drafts.length>=2);
  await p.locator('#recovery .row button:first-child').filter({hasText:'test'}).first().click();
  await p.locator('#status button').last().waitFor();
  await content().filter({hasText:'crash'}).waitFor();
  assert((await content().innerText()).includes('crash'));
  await p.keyboard.press('Control+w');
  await p.keyboard.press('Escape');
  assert((await content().innerText()).includes('crash'));
  await p.keyboard.press('Control+w');
  await p.getByRole('button',{name:'Discard',exact:true}).last().click();
  await p.waitForSelector('.tab',{state:'detached'});
  await p.keyboard.press('Control+,');
  await p.locator('#panel select').first().selectOption('ar');
  await p.locator('#panel select').nth(1).selectOption('dark');
  await p.keyboard.press('Escape');
  await p.waitForSelector('html[dir=rtl][data-theme=dark]');
  await p.screenshot({path:path.join(tmp,'arabic.png'),scale:'css'});
  await stop();
  await launch([project,sample,path.resolve('assets/field-notes.pdf'),output]);
  await p.locator('.tab').nth(3).waitFor();
  await p.locator('#status button').last().waitFor();
  assert((await content().innerText()).includes('update'));
  assert(!(await content().innerText()).includes('crash'));
  await tab(0).click();
  fs.appendFileSync(project,'changed');
  await tab(1).click();await tab(0).click();
  await p.waitForSelector('#status button:nth-of-type(2)');
  const extra=path.join(tmp,'another.txt');
  fs.writeFileSync(extra,'Single instance');
  const second=spawn(exe,[extra],{env,windowsHide:true,stdio:'ignore'});
  await once(second,'exit');
  await p.locator('.tab').nth(4).waitFor();
  await content().filter({hasText:'Single instance'}).waitFor();
  assert((await content().innerText()).includes('Single instance'));
  const third=spawn(exe,[sheet],{env,windowsHide:true,stdio:'ignore'});
  await once(third,'exit');
  await p.locator('.tab').nth(5).waitFor();
  await p.locator('#status button').last().waitFor();
  const workbook=p.frames().filter(f=>f.url().includes('/sheets/')).at(-1);
  await workbook.evaluate(()=>daftar.doc.setInput(daftar.sheet,0,0,'مرحبا'));
  await p.waitForFunction(()=>document.querySelector('.tab.current').textContent.includes('•'));
  await p.keyboard.press('Control+s');
  await p.waitForFunction(()=>!document.querySelector('.tab.current').textContent.includes('•'));
  assert.equal(JSON.parse(fs.readFileSync(sheet,'utf8')).data.sheets[0].cells[0][1].v,'مرحبا');
  await stop();
  assert.deepEqual(errors,[]);
  console.log('PASS crash recovery, Cancel and Discard, Arabic dark, multi-file launch, export readback and external change detection');
} finally {
  if(proc&&proc.exitCode===null&&!proc.killed)proc.kill();
  if(browser?.isConnected())await browser.close();
}
