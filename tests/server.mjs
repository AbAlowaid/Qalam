// Tiny static server for tests: node tests/server.mjs [port]
import http from 'http'; import fs from 'fs'; import path from 'path'; import { fileURLToPath } from 'url';
const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const types = { '.webp':'image/webp', '.jpg':'image/jpeg', '.html':'text/html', '.js':'text/javascript', '.mjs':'text/javascript', '.css':'text/css', '.ttf':'font/ttf', '.json':'application/json', '.pdf':'application/pdf', '.svg':'image/svg+xml', '.png':'image/png', '.webmanifest':'application/manifest+json' };
export function serve(port = 0) {
  return new Promise(res => {
    const s = http.createServer((req, rsp) => {
      let p = decodeURIComponent(req.url.split('?')[0]); if (p.endsWith('/')) p += 'index.html';
      const f = path.join(root, p);
      if (!f.startsWith(root) || !fs.existsSync(f) || fs.statSync(f).isDirectory()) { rsp.writeHead(404); rsp.end('nf'); return; }
      rsp.writeHead(200, { 'content-type': types[path.extname(f)] || 'application/octet-stream' }); fs.createReadStream(f).pipe(rsp);
    }).listen(port, () => res({ server: s, port: s.address().port }));
  });
}
if (process.argv[1] === fileURLToPath(import.meta.url)) { const { port } = await serve(Number(process.argv[2]) || 8099); console.log('http://localhost:' + port); }
