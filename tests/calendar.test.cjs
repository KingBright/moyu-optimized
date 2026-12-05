const test=require('node:test');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const vm=require('node:vm');
const core=require('../core.js');
const art=require('../assets/pond-calendar/manifest.json');
function calendar(extra={}){
  const env={Date,console,POND_CALENDAR_ART:art,PondCore:core,...extra};vm.createContext(env);
  vm.runInContext(fs.readFileSync(require.resolve('../calendar.js'),'utf8'),env);
  return env.PondCalendar;
}
test('荒池始终只有同一张完整底图，12 张月度图都是透明植物装饰',()=>{
  assert.equal(art.foundation,'assets/pond-calendar/foundation.png');assert.equal(art.months.length,12);
  assert.deepEqual(art.water,core.POND_MAPS.autumn.water);assert.deepEqual(art.rocks,core.POND_MAPS.autumn.rocks);
  const bed=fs.readFileSync(require.resolve('../'+art.foundation));
  assert.deepEqual([bed.readUInt32BE(16),bed.readUInt32BE(20)],[3840,2160]);
  assert.deepEqual(art.plantResolution,[3840,2160],'植物保留原生 4K 细节');
  for(const month of art.months){
    const file=fs.readFileSync(require.resolve('../'+month.image));assert.equal(file.subarray(8,12).toString(),'WEBP');
    assert.equal(file.subarray(12,16).toString(),'VP8X');assert.ok(file[20]&16,'植物层必须有真实透明通道');
    assert.deepEqual([file.readUIntLE(24,3)+1,file.readUIntLE(27,3)+1],[3840,2160],'不能把植物层先缩到 1080p 再放大');
  }
});
test('同一真实日期在重开后保持同样草木状态，按日缓慢推进而非播放计时',()=>{
  const api=calendar(),date=new Date(2026,3,12,9,30);
  const first=api.at(date),reopened=api.at(new Date(date));assert.deepEqual(first,reopened);
  const morning=api.at(new Date(2026,3,12,9,30)),evening=api.at(new Date(2026,3,12,21,30));
  assert.equal(morning.month,evening.month);assert.ok(evening.progress>morning.progress);
  assert.ok(Math.abs(evening.growth.canopy-morning.growth.canopy)<.03);
  const march=api.at(new Date(2026,2,1)),july=api.at(new Date(2026,6,1));
  assert.ok(march.growth.grass<july.growth.grass);assert.ok(march.growth.canopy<july.growth.canopy*.1);
});
test('月末、跨年和闰年保持连续，不在时间节点整层重置',()=>{
  const api=calendar();
  for(const [before,after] of [[new Date(2026,0,31,23,59),new Date(2026,1,1)],
    [new Date(2026,11,31,23,59),new Date(2027,0,1)],[new Date(2028,1,29,23,59),new Date(2028,2,1)]]){
    const a=api.at(before),b=api.at(after);assert.equal(a.next,b.month);
    for(const key of Object.keys(a.growth))assert.ok(Math.abs(a.growth[key]-b.growth[key])<1e-7,key);
  }
  assert.equal(api.at(new Date(2028,1,29)).progress,28/29);
  assert.equal(api.at(new Date(2026,1,28)).progress,27/28);
});
test('四季按钮只预览同一荒池上的装饰，南半球物候错开半年',()=>{
  const api=calendar(),date=new Date(2026,11,5,12);
  for(const season of api.ORDER){const a=api.at(date,{previewSeason:season});assert.equal(a.season,season);assert.equal(a.preview,true);assert.equal(a.t,0,'季节预览应呈现完整关键帧，不能提前混入下月');}
  const south=api.at(date,{southernHemisphere:true});assert.equal(south.season,'summer');assert.equal(south.month,5);
});
test('植物只加载相邻两个月，异步完成顺序不会覆盖用户后来选择的日期',async()=>{
  const loads=[];
  class Image{
    constructor(){this.width=1920;this.height=1080;}
    set src(value){this.source=value;loads.push(this);}
    decode(){return Promise.resolve();}
  }
  const ctx=new Proxy({}, {get(o,k){return o[k]||(o[k]=()=>{});}});
  const api=calendar({Image});const layer=new api.Plants({style:{},width:1,height:1,getContext:()=>ctx});
  const january=layer.setDate(api.at(new Date(2026,0,3)));
  const april=layer.setDate(api.at(new Date(2026,3,6)));
  loads[2].onload();loads[3].onload();await april;assert.equal(layer.visibleState.month,3);
  loads[0].onload();loads[1].onload();await january;assert.equal(layer.visibleState.month,3);
  assert.deepEqual([...layer.cache.keys()],[3,4]);
  const again=layer.setDate(api.at(new Date(2026,3,7)));await again;assert.equal(loads.length,4);
  layer.dispose();assert.equal(layer.cache.size,0);assert.equal(layer.canvas.width,1);
});

test('日历四季的荷丛始终可见：秋冬残荷不变透明，横竖屏都留在水里',()=>{
  const window={PondCore:core,POND_CALENDAR_ART:art};
  const env={window,console,Date};vm.createContext(env);
  for(const file of ['gl.js','art.js','scene.js','calendar.js'])vm.runInContext(fs.readFileSync(require.resolve('../'+file),'utf8'),env);
  window.PondCalendar.ready=true;
  const settings={weather:'sunny',night:false,turtles:false,butterflies:false,crabs:false};
  for(const [w,h] of [[1280,720],[1258,865],[390,844]])for(const season of window.PondCalendar.ORDER){
    const calls=[],sprites=new Proxy({}, {get:(_,name)=>({name})});
    const bed=window.PondGL.fitBed(3840,2160,w,h,true);
    const R={sprites,imageToScreen:(x,y)=>window.PondGL.bedToScreen(bed,x/2560,y/1440,w,h),drop(){},floater(){},sprite(){},plant(...args){calls.push(args);}};
    const rnd=core.randomSeed(41),sim=new core.PondSimulation([],w,h,rnd,[],false);
    const scene=new window.PondScene.PondScene(R,sim,rnd);
    scene.calendarState=window.PondCalendar.at(new Date(2026,11,5),{previewSeason:season});
    scene.setSeason(season);scene.layout(w,h);scene.draw(settings);
    const lotus=calls.filter(c=>c[0]==='plants'&&String(c[1].name).startsWith('lotus'));
    assert.ok(lotus.length>=4,`${season} ${w}×${h} 不能漏画荷丛`);
    for(const c of lotus.filter(c=>c[1].name!=='lotusBud'&&c[1].name!=='lotusFlower'))assert.equal(c[10][3],1,'已有荷叶、残荷和莲蓬保持实色，日历只影响新芽与开花');
    for(const p of scene.lotusPlants){
      assert.ok(p.x>0&&p.x<w&&p.y>0&&p.y<h,'荷丛留在可见画面');
      assert.ok(sim.isWater(p.x,p.y,p.r),'荷丛留在秋图固定水域');
    }
    if(season==='spring')assert.ok(lotus.some(c=>c[1].name==='lotusBud'),'春季保留可见花苞');
    if(season==='summer')assert.ok(lotus.some(c=>c[1].name==='lotusFlower'),'夏季保留开放的荷花');
    if(season==='winter')assert.ok(lotus.some(c=>c[1].name==='lotusDryPod'),'冬季保留莲蓬');
  }
});
