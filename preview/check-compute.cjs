// SPDX-License-Identifier: GPL-3.0-or-later
// Exercise the packaged Wasm and WebGPU driver for a complete trajectory.
// A single copy and a copy in a changing batch must evolve independently.
const {chromium}=require("playwright-core");
const {pathToFileURL}=require("node:url");

async function trajectory(roll){
  const decode=s=>Uint8Array.from(atob(s),c=>c.charCodeAt(0));
  const module=await WebAssembly.compile(decode(binary));
  const device=await createCompute(computeSource);
  const local=typeof fitted!=="undefined";
  function make(index){
    const sim=new WebAssembly.Instance(module).exports;
    let vertex,count,sign=1;
    if(local){
      const bytes=decode(fitted[index]),ptr=sim.reserve(bytes.length/4);
      new Uint8Array(sim.memory.buffer,ptr,bytes.length).set(bytes);
      if(!sim.dress(true,1,bundle?.fabrics[0].knit??0)||!sim.breakable())throw Error("fit failed");
      const [n,t,r,s]=new Uint32Array(bytes.buffer,0,4);
      count=n;
      const rings=new Float32Array(bytes.buffer,28+12*(n+t));
      const p=new Float32Array(bytes.buffer,28,n*3);
      sign=Math.sign(p[0]);
      const z=roll?rings[2]:.6*rings[2]+.4*rings[(r-1)*(9+s)+2];
      let best=Infinity;
      for(let i=0;i<n;i++){
        const d=(p[3*i]-sign*(roll ? .087 : .085))**2+(p[3*i+2]-z)**2;
        const score=roll?d:d-p[3*i+1]*.00065;
        if((roll||d<=.009**2)&&score<best){vertex=i;best=score;}
      }
    }else{
      sim.reset(true,1);
      count=sim.rows()*sim.around();vertex=sim.around()*((sim.rows()-1)/2)+1;
    }
    if(vertex===undefined||!(local&&!roll?sim.pinch_local:sim.grab)(vertex,roll?1.5:local?2.5:1))throw Error("grab failed");
    function positions(){
      const ptr=sim.positions();
      return new Float32Array(sim.memory.buffer,ptr,count*3);
    }
    return {sim,index,positions,input(tick){
      if(tick<=90)sim.drag(roll?0:local?sign*.000825:.000575,0,roll?-.00135:0);
      if(tick===165)sim.release();
    }};
  }
  const solo=make(0),cpu=make(0),pair=make(0),other=make(1);
  let cpuFirst=0,gpuFirst=0,peakRms=0,peakBatch=0;
  try{
    for(let i=1;i<=480;i++){
      const batch=i<=120?[other,pair]:[pair];
      for(const p of [solo,cpu,...batch])p.input(i);
      cpu.sim.tick();
      await device.solve([solo],()=>{});
      await device.solve(batch,()=>pair.positions());
      if(!cpuFirst&&cpu.sim.split_count())cpuFirst=i;
      if(!gpuFirst&&pair.sim.split_count())gpuFirst=i;
      if(i%10===0){
        const a=solo.positions(),b=pair.positions(),c=cpu.positions();
        let sum=0;
        for(let j=0;j<a.length;j++){
          peakBatch=Math.max(peakBatch,1000*Math.abs(a[j]-b[j]));
          sum+=(b[j]-c[j])**2;
        }
        peakRms=Math.max(peakRms,1000*Math.sqrt(3*sum/a.length));
        if(!(peakBatch<.01&&Number.isFinite(peakRms)))throw Error("Batch drift or invalid pose "+[i,peakBatch,peakRms]);
      }
      if(i>165&&!solo.moving&&!pair.moving){
        if(roll&&(cpuFirst||gpuFirst))throw Error("Unexpected cuff rupture");
        if(local&&!roll&&(!cpuFirst||!gpuFirst||!other.sim.split_count()))throw Error("Expected physical splits on both pieces");
        const result={cpuFirst,gpuFirst,cpuSplits:cpu.sim.split_count(),gpuSplits:pair.sim.split_count(),
          peakBatchMm:peakBatch,peakMappedRmsVsCpuMm:peakRms,settled:i};
        pair.sim.again();device.invalidate();
        if(pair.sim.split_count()||pair.sim.tick())throw Error("Reset did not settle");
        return result;
      }
    }
    throw Error("Did not settle");
  }finally{device.close();}
}

(async()=>{
  const browser=await chromium.launch({channel:"chrome",headless:true});
  try{
    const page=await browser.newPage();
    await page.goto(pathToFileURL(process.argv[2]??"target/Tactile.html").href);
    console.log(await page.evaluate(trajectory,false));
    if(await page.locator("#both").count())console.log(await page.evaluate(trajectory,true));
    await page.locator("#compute").check();
    await page.waitForFunction(()=>document.querySelector("#backend").textContent==="WebGPU");
    const fitted=await page.locator("#both").count();
    if(fitted)await page.locator("#both").check();
    await page.locator("#fine").check();
    await page.locator("#edge").click();
    await page.waitForFunction(()=>document.querySelector("#ms").textContent.includes("ms"));
    await page.locator("#reset").click();
    await page.waitForFunction(()=>document.querySelector("#state").textContent==="Ready");
    await page.locator("#patch").click();
    await page.waitForFunction(()=>document.querySelector("#state").textContent==="At rest");
    if(await page.locator("#backend").textContent()!=="WebGPU")throw Error("Unexpected CPU fallback");
  }finally{await browser.close();}
})().catch(err=>{console.error(err);process.exitCode=1;});
