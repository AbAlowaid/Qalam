// Assemble an offline inventory with the notices supplied by locked Windows crates.
import {execFileSync} from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
const cargo=JSON.parse(execFileSync('cargo',['metadata','--locked','--manifest-path','src-tauri/Cargo.toml','--format-version','1','--filter-platform','x86_64-pc-windows-msvc'],{maxBuffer:16_000_000}));
const licenses=new Map();
const records=[];
for(const pkg of cargo.packages.filter(p=>p.source)){
  const dir=path.dirname(pkg.manifest_path);
  records.push(pkg.name+' '+pkg.version+'   '+pkg.license+'   https://crates.io/crates/'+pkg.name+'/'+pkg.version);
  for(const file of fs.readdirSync(dir).filter(s=>/^(licen[cs]e|copying|notice)([-._]|$)/i.test(s))){
    const location=path.join(dir,file);
    if(!fs.statSync(location).isFile())continue;
    const body=fs.readFileSync(location,'utf8').trim();
    if(!licenses.has(body))licenses.set(body,[]);
    licenses.get(body).push(pkg.name+' '+pkg.version+' / '+file);
  }
}
const sections=[fs.readFileSync('desktop/THIRD_PARTY.md','utf8'),records.join('\n')];
for(const [body,names] of licenses)sections.push(names.join(', ')+'\n\n'+body);
fs.mkdirSync('src-tauri/target/release',{recursive:true});
fs.writeFileSync('src-tauri/target/release/THIRD-PARTY.txt',sections.join('\n\n--------------------------------\n\n'));
console.log(records.length,'Windows dependency records and',licenses.size,'distinct notice texts');
