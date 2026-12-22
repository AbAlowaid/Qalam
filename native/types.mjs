// Writes the "Open with" lists of both installers from the types the connected editors open.
import fs from 'node:fs';
import {fileURLToPath} from 'node:url';

process.chdir(fileURLToPath(new URL('.', import.meta.url)));
const used = [...fs.readFileSync('src/editors.rs', 'utf8').matchAll(/warraq_(\w+)::OPENS/g)].map(m => m[1]);
const types = [...new Set(used.flatMap(name => {
  const list = fs.readdirSync(`crates/${name}/src`, {recursive: true}).filter(f => f.endsWith('.rs')).map(f => `crates/${name}/src/${f}`)
    .map(f => /pub const OPENS: &\[&str\] = &\[([^\]]*)\]/.exec(fs.readFileSync(f, 'utf8'))).find(Boolean);
  if (!list) throw Error('No types in ' + name);
  return [...list[1].matchAll(/"([a-z0-9]+)"/g)].map(m => m[1]);
}))].sort();
if (!types.length) throw Error('No types');
fs.mkdirSync('target/release', {recursive: true});
fs.writeFileSync('target/release/types.nsh', types.map(t => `!insertmacro Type "${t}"\n`).join(''));
fs.writeFileSync('target/release/types.wxi', '<?xml version="1.0" encoding="UTF-8"?>\n<Include xmlns="http://schemas.microsoft.com/wix/2006/wi">\n' +
  types.map(t => `  <RegistryValue Key="SupportedTypes" Name=".${t}" Type="string" Value=""/>\n`).join('') + '</Include>\n');
console.log(types.length, 'file types:', types.join(' '));
