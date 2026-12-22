// Only ship runtime assets. Browser builds continue to use the original HTML.
import {cpSync, mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync} from 'node:fs';
import {fileURLToPath} from 'node:url';
process.chdir(fileURLToPath(new URL('../',import.meta.url)));
rmSync('dist',{force:true,recursive:true});
mkdirSync('dist/desktop',{recursive:true});
for (const dir of ['css','js','icons','assets','fonts','vendor','pdf','sheets','midad','minbar','manifest.webmanifest']) {
  cpSync(dir,'dist/'+dir,{recursive:true});
}
for (const file of readdirSync('desktop').filter(f=>/\.(css|js|html)$/.test(f))) {
  cpSync('desktop/'+file,file==='index.html'?'dist/index.html':'dist/desktop/'+file);
}
for (const tool of ['pdf','sheets','midad','minbar']) {
  const path='dist/'+tool+'/index.html';
  let i=0;
  const html=readFileSync(path,'utf8').replace(/<script>([\s\S]*?)<\/script>/g,(_,code)=>{
    const src='boot'+(i++)+'.js';
    writeFileSync('dist/'+tool+'/'+src,code);
    return '<script src="'+src+'"></script>';
  });
  writeFileSync(path,html.replace('</head>','<link rel="stylesheet" href="../desktop/frame.css"><script src="../desktop/frame.js"></script></head>'));
}
