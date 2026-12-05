// Authoring only. Use the same lotus sprites, layout and calendar as the app.
// Pass an installed @napi-rs/canvas module path as argv[2] when it is not local.
const fs=require('node:fs'),path=require('node:path'),vm=require('node:vm');
const kit=require(process.argv[2]||'@napi-rs/canvas');
const root=path.resolve(__dirname,'..'),out=path.join(root,'output/pond-calendar');
const art=require(path.join(root,'assets/pond-calendar/manifest.json'));
const core=require(path.join(root,'core.js'));
const window={PondCore:core,POND_CALENDAR_ART:art};
const env={window,Date,console,ImageData:kit.ImageData,Path2D:kit.Path2D,
  document:{createElement(){return kit.createCanvas(1,1);}}};
vm.createContext(env);
for(const file of ['art.js','gl.js','scene.js','calendar.js'])vm.runInContext(fs.readFileSync(path.join(root,file),'utf8'),env);
window.PondCalendar.ready=true;
const settings={weather:'sunny',night:false,turtles:false,butterflies:false,crabs:false,rainAmount:.5,snowAmount:.5};
const font='/System/Library/Fonts/STHeiti Light.ttc';
const chinese=fs.existsSync(font)&&kit.GlobalFonts.registerFromPath(font,'PondPreview');
async function main(){
  fs.mkdirSync(out,{recursive:true});
  const foundation=await kit.loadImage(path.join(root,art.foundation));
  const originalLotus=await kit.loadImage(path.join(root,'assets/lotus-original.png'));
  const sprites=Object.assign(window.PondArt.miscSprites(),window.PondArt.originalLotusSprites(originalLotus));
  const sheet=kit.createCanvas(1920,1164),sc=sheet.getContext('2d');
  sc.fillStyle='#182622';sc.fillRect(0,0,sheet.width,sheet.height);
  const labels=['春 · 荷叶与花苞','夏 · 荷花盛开','秋 · 黄叶与莲蓬','冬 · 残荷与枯梗'];
  const audit=[];
  for(const [i,season] of window.PondCalendar.ORDER.entries()){
    const state=window.PondCalendar.at(new Date(2026,11,5),{previewSeason:season});
    const plants=await kit.loadImage(path.join(root,art.months[state.month].image));
    const world=kit.createCanvas(1920,1080);
    const R=window.PondGL.createRenderer(world,foundation,sprites,null,null,{width:2560,height:1440},true);
    R.resize(1920,1080,1,'high');
    const rnd=core.randomSeed(41),sim=new core.PondSimulation([],1920,1080,rnd,[],false);
    const scene=new window.PondScene.PondScene(R,sim,rnd);
    scene.calendarState=state;scene.setSeason(season);scene.layout(1920,1080);
    scene.setLook('sunny',false,undefined,settings);scene.draw(settings);R.render(0,0,scene.look);
    const image=kit.createCanvas(1920,1080),ctx=image.getContext('2d');
    ctx.drawImage(foundation,0,0,1920,1080);ctx.drawImage(world,0,0);ctx.drawImage(plants,0,0,1920,1080);
    const filename=`month-${String(state.month+1).padStart(2,'0')}.jpg`;
    fs.writeFileSync(path.join(out,filename),image.toBuffer('image/jpeg',{quality:94}));
    const thumb=kit.createCanvas(320,180);thumb.getContext('2d').drawImage(image,0,0,320,180);
    fs.writeFileSync(path.join(root,`assets/pond-calendar/${season}-thumb.jpg`),thumb.toBuffer('image/jpeg',{quality:93}));
    const x=i%2*960,y=Math.floor(i/2)*582;
    sc.fillStyle='#ecf0dd';sc.font=chinese?'28px PondPreview':'24px sans-serif';sc.fillText(chinese?labels[i]:season,x+18,y+31);
    sc.drawImage(image,x,y+42,960,540);
    audit.push({season,lotus:scene.lotusPlants.map(p=>({sprite:p.sprite,x:p.x,y:p.y})),newStalks:scene.lotusBuds.length});
    R.dispose();
  }
  const bytes=sheet.toBuffer('image/jpeg',{quality:94});
  fs.writeFileSync(path.join(out,'four-seasons-complete.jpg'),bytes);
  fs.mkdirSync(path.join(out,'correction'),{recursive:true});
  fs.writeFileSync(path.join(out,'correction/four-seasons-final.jpg'),bytes);
  fs.writeFileSync(path.join(out,'preview-lotus-audit.json'),JSON.stringify(audit,null,2)+'\n');
  console.log('Rendered all four previews with the production lotus layer');
}
main().catch(error=>{console.error(error);process.exitCode=1;});
