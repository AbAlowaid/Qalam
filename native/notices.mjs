// No network access. Resolve just the packages selected for the Windows build.
import {execFileSync} from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import {fileURLToPath} from 'node:url';

process.chdir(fileURLToPath(new URL('.', import.meta.url)));
const {packages, resolve} = JSON.parse(execFileSync('cargo', [
  'metadata', '--locked', '--offline', '--format-version', '1',
  '--filter-platform', 'x86_64-pc-windows-msvc'
], {maxBuffer: 16_000_000}));
const app = packages.find(p => p.id === resolve.root);
const records = [];
const licenses = new Map();
for (const p of packages.filter(p => p.source)) {
  const label = p.name + ' ' + p.version;
  records.push(label + '  ' + p.license + '  https://crates.io/crates/' + p.name + '/' + p.version);
  // alloc-stdlib ships from a subdirectory of the alloc-no-stdlib repository.
  const owner = p.name === 'alloc-stdlib'
    ? packages.find(other => other.name === 'alloc-no-stdlib' && other.repository === p.repository)
    : p;
  const dir = path.dirname(owner.manifest_path);
  const files = fs.readdirSync(dir, {withFileTypes: true})
    .filter(f => f.isFile() && /^(licen[cs]e|copying|notice|unlicense)([-._]|$)/i.test(f.name));
  if (!files.length) throw Error('Missing notice for ' + label);
  for (const file of files) {
    const body = fs.readFileSync(path.join(dir, file.name), 'utf8').trim();
    if (!licenses.has(body)) licenses.set(body, []);
    licenses.get(body).push(label + ' / ' + file.name);
  }
}
const sections = [
  'Warraq Native Preview ' + app.version + ' — Windows x64\nThird-party dependencies and build tools',
  'IBM Plex Sans Arabic — Copyright 2019 IBM Corp. All rights reserved.\nTinos — Copyright 2026 The Tinos Project Authors (https://github.com/googlefonts/tinos)\nAmiri — ' + fs.readFileSync('FONT-LICENSE.txt','utf8'),
  records.join('\n'),
  ...Array.from(licenses, ([body, labels]) => labels.join(', ') + '\n\n' + body)
];
if (process.env.NSIS_HOME) {
  sections.push('NSIS installer\n' + fs.readFileSync(path.join(process.env.NSIS_HOME, 'COPYING'), 'utf8'));
}
const release = 'target/release';
fs.mkdirSync(release, {recursive:true});
fs.writeFileSync(release + '/THIRD-PARTY.txt', sections.join('\n\n--------------------------------\n\n'));
console.log(records.length, 'dependencies and', licenses.size, 'distinct notice texts');
