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
const apache = packages.map(p => path.join(path.dirname(p.manifest_path), 'LICENSE-APACHE'))
  .filter(f => fs.existsSync(f)).map(f => fs.readFileSync(f, 'utf8').trim())
  .find(t => t.startsWith('Apache License') && t.includes('END OF TERMS AND CONDITIONS'));
if (!apache) throw Error('Missing Apache text');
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
  if (!files.length) {
    // Some packages ship only a license comment, or offer the standard Apache text by name.
    const head = /^\s*\/\*[\s\S]*?\*\//.exec(fs.readFileSync(path.join(dir, 'src/lib.rs'), 'utf8'))?.[0];
    const text = head?.includes('Permission is hereby granted')
      ? head.trim()
      : /Apache-2\.0/.test(p.license) && !/ AND /.test(p.license) ? apache : null;
    if (!text) throw Error('Missing notice for ' + label);
    if (!licenses.has(text)) licenses.set(text, []);
    licenses.get(text).push(label + ' (' + p.authors.join(', ').replace(/ <[^>]*>/g, '') + ')');
  }
  for (const file of files) {
    const body = fs.readFileSync(path.join(dir, file.name), 'utf8').trim();
    if (!licenses.has(body)) licenses.set(body, []);
    licenses.get(body).push(label + ' / ' + file.name);
  }
}
// Copyright lines come from the font files, so the list always matches what is shipped.
function fonts() {
  const found = new Map();
  for (const file of fs.readdirSync('../fonts').filter(f => f.endsWith('.ttf'))) {
    const d = fs.readFileSync('../fonts/' + file);
    const names = {};
    for (let i = 0; i < d.readUInt16BE(4); i++) {
      const at = 12 + 16 * i;
      if (d.toString('latin1', at, at + 4) !== 'name') continue;
      const table = d.readUInt32BE(at + 8);
      const text = table + d.readUInt16BE(table + 4);
      for (let k = 0; k < d.readUInt16BE(table + 2); k++) {
        const [platform, , language, id, length, offset] = Array.from({length: 6}, (_, n) => d.readUInt16BE(table + 6 + 12 * k + 2 * n));
        if (platform === 3 && language === 0x409) {
          names[id] = Buffer.from(d.subarray(text + offset, text + offset + length)).swap16().toString('utf16le');
        }
      }
    }
    if (!/Open Font License/i.test((names[13] || '') + (names[0] || ''))) throw Error('Unexpected font license in ' + file);
    found.set(names[16] || names[1], names[0].trim().replace(/\s+/g, ' '));
  }
  return Array.from(found, ([name, copyright]) => name + ': ' + copyright);
}
const sections = [
  'Warraq Native ' + app.version + ' — Windows x64\nThird-party dependencies and build tools',
  'Bundled fonts, all under the SIL Open Font License 1.1\n\n' + fonts().join('\n'),
  fs.readFileSync('FONT-LICENSE.txt', 'utf8'),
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
