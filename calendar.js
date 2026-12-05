// A permanent bare pond. Only its plant decoration follows the real calendar.
(function(root){
  'use strict';
  const ORDER=['spring','summer','autumn','winter'],PRESETS={spring:3,summer:6,autumn:9,winter:11};
  const STAGES=['冬藏','冬藏','萌草','添叶开花','春盛','入夏','繁茂','夏末','初秋','秋色','落叶','冬藏'];
  const clamp=v=>Math.max(0,Math.min(1,v)),smooth=v=>{v=clamp(v);return v*v*(3-2*v);};
  const art=()=>root.POND_CALENDAR_ART;
  const SEASON_OF_MONTH=['winter','winter','spring','spring','spring','summer','summer','summer','autumn','autumn','autumn','winter'];
  function at(date=new Date(),options={}){
    if(!(date instanceof Date)||!Number.isFinite(date.getTime()))throw Error('Invalid calendar date');
    const year=date.getFullYear(),realMonth=date.getMonth(),day=date.getDate();
    let month=realMonth,progress=(day-1+(date.getHours()*60+date.getMinutes())/1440)/new Date(year,realMonth+1,0).getDate();
    const preview=ORDER.includes(options.previewSeason);
    if(preview){month=PRESETS[options.previewSeason];progress=0;}
    else if(options.southernHemisphere)month=(month+6)%12;
    const next=(month+1)%12,t=smooth(progress),season=SEASON_OF_MONTH[month];
    const growth={};
    if(art())for(const key of Object.keys(art().months[month].growth))growth[key]=art().months[month].growth[key]*(1-t)+art().months[next].growth[key]*t;
    const stamp=`${year}-${String(realMonth+1).padStart(2,'0')}-${String(day).padStart(2,'0')}`;
    return{year,month,next,progress,t,season,growth,date:stamp,preview,
      key:`${stamp}:${date.getHours()}:${date.getMinutes()}:${month}:${preview}`,
      label:preview?`${root.PondCore?.SEASONS?.[options.previewSeason]?.name||options.previewSeason}季预览`:`${realMonth+1}月${day}日 · ${STAGES[month]}`};
  }
  function mask(){
    const c=root.document.createElement('canvas');c.width=1920;c.height=1080;const ctx=c.getContext('2d');
    const path=pts=>{ctx.beginPath();pts.forEach(([u,v],i)=>i?ctx.lineTo(u*c.width,v*c.height):ctx.moveTo(u*c.width,v*c.height));ctx.closePath();};
    ctx.fillStyle='#f00';ctx.fillRect(0,0,c.width,c.height);ctx.globalCompositeOperation='destination-out';path(art().water);ctx.fill();
    ctx.globalCompositeOperation='source-over';for(const rock of art().rocks){path(rock);ctx.fill();}return c;
  }
  async function image(src){
    const im=new root.Image();im.decoding='async';await new Promise((ok,no)=>{im.onload=ok;im.onerror=()=>no(Error('Calendar pond artwork unavailable'));im.src=src;});
    if(im.decode)await im.decode();return im;
  }
  async function load(){
    const bed=await image(root.POND_CALENDAR_IMAGES?.foundation||art().foundation);api.ready=true;return bed;
  }
  class Plants{
    constructor(canvas){this.canvas=canvas;this.ctx=canvas.getContext('2d');this.cache=new Map();this.generation=0;this.dirty=true;this.disposed=false;this.state=null;}
    async setDate(state){
      if(this.disposed)return;
      const generation=++this.generation;this.state=state;
      const wanted=[state.month,state.next];
      try{
        const images=await Promise.all(wanted.map(month=>{
          if(!this.cache.has(month))this.cache.set(month,image(root.POND_CALENDAR_IMAGES?.months?.[month]||art().months[month].image).catch(e=>{this.cache.delete(month);throw e;}));
          return this.cache.get(month);
        }));
        if(this.disposed||generation!==this.generation)return;
        this.a=images[0];this.b=images[1];this.visibleState=state;this.dirty=true;
        for(const key of this.cache.keys())if(!wanted.includes(key))this.cache.delete(key);
      }catch(error){if(generation===this.generation)console.warn('Plant decoration unavailable; retaining the current decoration',error);}
    }
    resize(w,h,R,quality='high'){
      this.R=R;const d=Math.min(root.devicePixelRatio||1,quality==='eco'?1:1.5,Math.sqrt(3840*2160/(w*h)));this.dpr=d;
      const cw=Math.round(w*d),ch=Math.round(h*d);if(this.canvas.width!==cw)this.canvas.width=cw;if(this.canvas.height!==ch)this.canvas.height=ch;this.dirty=true;
    }
    draw(look={}){
      if(this.disposed||!this.R)return;
      const bright=Math.round((look.bright??1)*100)/100,sat=Math.round((look.sat??1)*100)/100;
      const filter=`brightness(${bright}) saturate(${sat})`;if(filter!==this.filter){this.canvas.style.filter=filter;this.filter=filter;}
      if(!this.dirty||!this.a||!this.b)return;this.dirty=false;
      const c=this.ctx,d=this.dpr;c.setTransform(1,0,0,1,0,0);c.clearRect(0,0,this.canvas.width,this.canvas.height);
      const [x,y]=this.R.imageToScreen(0,0),[ux,uy]=this.R.imageToScreen(2560,0),[vx,vy]=this.R.imageToScreen(0,1440);
      c.setTransform((ux-x)*d/this.a.width,(uy-y)*d/this.a.width,(vx-x)*d/this.a.height,(vy-y)*d/this.a.height,x*d,y*d);
      // Add premultiplied contributions so common leaves do not fade halfway
      // through a month. The result is still one transparent decoration layer.
      c.globalAlpha=1-this.visibleState.t;c.drawImage(this.a,0,0);
      c.globalCompositeOperation='lighter';c.globalAlpha=this.visibleState.t;c.drawImage(this.b,0,0);
      c.globalCompositeOperation='source-over';c.globalAlpha=1;c.setTransform(1,0,0,1,0,0);
    }
    dispose(){this.disposed=true;this.generation++;this.cache.clear();this.a=this.b=null;this.canvas.width=this.canvas.height=1;}
  }
  const api={at,mask,load,Plants,ORDER,PRESETS,ready:false};root.PondCalendar=api;
  if(typeof module!=='undefined'&&module.exports)module.exports=api;
})(typeof window==='undefined'?globalThis:window);
