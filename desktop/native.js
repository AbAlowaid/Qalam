// Desktop IPC v1. Binary bodies bypass JSON. Only Rust can mint file grants.
/** @typedef {{id:string,name:string,path:string,size:number,modified:number|null}} Grant */
/** @typedef {{version:1,code:string}} FileError */
const {core,window:windows,event} = window.__TAURI__;
export const current = windows.getCurrentWindow();
export const call = core.invoke;
export const listen = event.listen;
export async function write(blob, name, target) {
  return call('save_file', new Uint8Array(await blob.arrayBuffer()), {headers:{
    'x-file-name':encodeURIComponent(name), 'x-file-id':target?.id || ''
  }});
}
export async function checkpoint(blob,id,name) {
  return call('checkpoint', new Uint8Array(await blob.arrayBuffer()), {headers:{
    'x-draft':id, 'x-name':encodeURIComponent(name)
  }});
}
export const read = grant => call('read_file',{id:grant.id});
export const release = grant => grant && call('release_file',{id:grant.id});
export function project(tool, blob) {
  return new Blob(['WRQ1', Uint8Array.of(tool), blob]);
}
export function unpack(bytes) {
  const header = new Uint8Array(bytes,0,5);
  if (String.fromCharCode(...header.slice(0,4)) !== 'WRQ1' || header[4]>3) throw {code:'invalid'};
  return {tool:header[4], data:new Blob([new Uint8Array(bytes,5)])};
}
