// This script is included only in the staged copy of each editor.
window.warraqDesktop = parent.attachEditor(window);
addEventListener('keydown', e => parent.workspaceKey(e), true);
addEventListener('click', e => {
  const a = e.target.closest?.('a[href]');
  if (!a || a.download) return;
  e.preventDefault();
  e.stopImmediatePropagation();
  const url = new URL(a.href);
  if (url.origin === location.origin) parent.workspaceLink(url.pathname);
},true);
function applyMotion() {
  document.documentElement.classList.toggle('quiet',parent.document.body.classList.contains('motionless'));
}
applyMotion();
addEventListener('storage',applyMotion);
addEventListener('DOMContentLoaded',()=>{
  for(const key of ['film','insp']) {
    const pane=document.querySelector('.work > .'+key);
    if(!pane)continue;
    const min=key==='film'?136:260, max=key==='film'?290:390;
    const setting='warraq.panel.'+key;
    const handle=document.createElement('div');
    handle.className='divider';
    handle.role='separator';
    handle.tabIndex=0;
    handle.setAttribute('aria-orientation','vertical');
    handle.setAttribute('aria-valuemin',min);
    handle.setAttribute('aria-valuemax',max);
    document.body.append(handle);
    const left=()=>pane.getBoundingClientRect().left<innerWidth/2;
    function place(){
      const pos=pane.getBoundingClientRect();
      handle.hidden=!pos.width||!pos.height;
      handle.setAttribute('aria-label',document.documentElement.lang==='ar'?'تغيير عرض اللوحة':'Resize panel');
      handle.setAttribute('aria-valuenow',Math.round(pos.width));
      Object.assign(handle.style,{top:pos.top+'px',height:pos.height+'px',left:((left()?pos.right:pos.left)-4)+'px'});
    }
    function set(width,save){
      const value=Math.min(max,Math.max(min,width));
      document.documentElement.style.setProperty('--desktop-'+key,value+'px');
      if(save)localStorage.setItem(setting,value);
    }
    if(+localStorage.getItem(setting))set(+localStorage.getItem(setting));
    new ResizeObserver(place).observe(pane);
    new MutationObserver(place).observe(document.documentElement,{attributes:true,attributeFilter:['dir']});
    addEventListener('resize',place);
    handle.onkeydown=e=>{
      if(!['ArrowLeft','ArrowRight'].includes(e.key))return;
      e.preventDefault();
      set(pane.offsetWidth+((e.key==='ArrowRight')===left()?10:-10),true);
    };
    handle.onpointerdown=e=>{
      if(e.button!==0||!e.isPrimary)return;
      const start=pane.offsetWidth,sign=left()?1:-1;
      handle.setPointerCapture(e.pointerId);
      const finish=commit=>{
        handle.onpointermove=handle.onlostpointercapture=handle.onpointerup=handle.onpointercancel=null;
        removeEventListener('keydown',escape,true);
        if(handle.hasPointerCapture(e.pointerId))handle.releasePointerCapture(e.pointerId);
        set(commit?pane.offsetWidth:start,commit);
      };
      const escape=k=>{if(k.key==='Escape')finish(false);};
      addEventListener('keydown',escape,true);
      handle.onpointermove=p=>{if(p.pointerId===e.pointerId)set(start+sign*(p.clientX-e.clientX));};
      handle.onpointerup=()=>finish(true);
      handle.onlostpointercapture=handle.onpointercancel=()=>finish(false);
    };
  }
});
