import {spawnSync} from 'node:child_process';
const suite = 'warraq daftar-details daftar-mobile undo-redo text-recovery signature-tabs-print engine xlsx-compat ods bench-large daftar-save daftar-pivot daftar-sparkline daftar-paste daftar-touch daftar-online viewport midad midad-save midad-docx midad-edit minbar minbar-save minbar-pptx minbar-edit editor-navigation platform-recent pwa qalam-desktop';
const failed=[];
for(const test of suite.split(' ')){
  console.log('RUN',test);
  const args=['tests/'+test+'.mjs'];
  if(test==='bench-large')args.push('--budget');
  const result=spawnSync(process.execPath,args,{stdio:'inherit',timeout:180000});
  if(result.status!==0){failed.push(test);console.error('FAILED',test,result.error||result.status);}
}
if(failed.length){console.error(failed);process.exitCode=1;}
