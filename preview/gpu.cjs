// SPDX-License-Identifier: GPL-3.0-or-later
// Run from the repository root after the capture example. Use a local
// page so no specimens ever leave the machine.
const {chromium}=require("playwright-core");
const {readFileSync}=require("node:fs");
const {pathToFileURL}=require("node:url");

async function createProbe(source){
  const adapter=await navigator.gpu?.requestAdapter({powerPreference:"high-performance"});
  if(!adapter)throw Error("No WebGPU adapter");
  const timing=adapter.features.has("timestamp-query");
  const device=await adapter.requestDevice({requiredFeatures:timing?["timestamp-query"]:[]});
  const module=device.createShaderModule({code:source});
  const errors=(await module.getCompilationInfo()).messages.filter(m=>m.type==="error");
  if(errors.length)throw Error(errors.map(e=>e.lineNum+" "+e.message).join("\n"));
  const layout=device.createBindGroupLayout({entries:Array.from({length:7},(_,binding)=>({
    binding,visibility:GPUShaderStage.COMPUTE,
    buffer:{type:binding===0?"uniform":binding===1?"storage":"read-only-storage",hasDynamicOffset:!binding}
  }))});
  const pipeline=await device.createComputePipelineAsync({
    layout:device.createPipelineLayout({bindGroupLayouts:[layout]}),compute:{module,entryPoint:"sweep"}
  });
  const U=GPUBufferUsage;
  const stride=device.limits.minUniformBufferOffsetAlignment;
  window.benchmark=async encoded=>{
    const bytes=Uint8Array.from(atob(encoded),c=>c.charCodeAt(0));
    let offset=0;
    function take(Type=Float32Array){
      const size=new Uint32Array(bytes.buffer,offset,1)[0];
      const data=new Type(bytes.buffer,offset+4,size);offset+=size*4+4;
      return data;
    }
    const material=take(),start=take(),vertices=take(),faces=take(),bends=take(),contacts=take();
    const reference=take(),production=take(),order=take(Uint32Array),groups=take(Uint32Array);
    if(offset!==bytes.length||!order.length||!groups.length)throw Error("Invalid probe");
    const count=groups.length,sweeps=material[9];
    const uniform=new Float32Array(count*stride/4);
    let at=0;
    groups.forEach((size,i)=>{
      uniform.set(material,i*stride/4);
      new Uint32Array(uniform.buffer,i*stride+48,2).set([at,size]);
      at+=size;
    });
    device.pushErrorScope("validation");
    const allocated=[];
    function allocate(size,usage){
      const b=device.createBuffer({size,usage});
      allocated.push(b);
      return b;
    }
    function upload(data,usage){
      const buffer=allocate(Math.max(data.byteLength,80),usage|U.COPY_DST);
      if(data.length)device.queue.writeBuffer(buffer,0,data);
      return buffer;
    }
    const initial=upload(start,U.COPY_SRC);
    const pos=allocate(start.byteLength,U.STORAGE|U.COPY_DST|U.COPY_SRC);
    const buffers=[upload(uniform,U.UNIFORM),pos,...[vertices,faces,bends,contacts,order].map(d=>upload(d,U.STORAGE))];
    const bind=device.createBindGroup({layout,entries:buffers.map((buffer,binding)=>({
      binding,resource:{buffer,size:binding?buffer.size:64}
    }))});
    const result=allocate(start.byteLength,U.COPY_DST|U.MAP_READ);
    const query=timing?device.createQuerySet({type:"timestamp",count:2}):null;
    const resolve=timing?allocate(16,U.QUERY_RESOLVE|U.COPY_SRC):null;
    const stamp=timing?allocate(16,U.MAP_READ|U.COPY_DST):null;
    const gpu=[],cpu=[];
    for(let i=0;i<45;i++){
      const mark=performance.now();
      const cmd=device.createCommandEncoder();
      cmd.copyBufferToBuffer(initial,0,pos,0,start.byteLength);
      const pass=cmd.beginComputePass(query?{timestampWrites:{
        querySet:query,beginningOfPassWriteIndex:0,endOfPassWriteIndex:1
      }}:{});
      pass.setPipeline(pipeline);
      for(let j=0;j<sweeps;j++)for(let g=0;g<count;g++){
        pass.setBindGroup(0,bind,[g*stride]);
        pass.dispatchWorkgroups(Math.ceil(groups[g]/64));
      }
      pass.end();
      if(query){
        cmd.resolveQuerySet(query,0,2,resolve,0);
        cmd.copyBufferToBuffer(resolve,0,stamp,0,16);
      }
      if(i===44)cmd.copyBufferToBuffer(pos,0,result,0,start.byteLength);
      device.queue.submit([cmd.finish()]);
      if(i>=5)cpu.push(performance.now()-mark);
      // Diagnostic reads only, outside the measured solve. No per-sweep readback.
      if(query){
        await stamp.mapAsync(GPUMapMode.READ);
        const [begin,end]=new BigUint64Array(stamp.getMappedRange());
        if(i>=5)gpu.push(Number(end-begin)/1e6);
        stamp.unmap();
      }else await device.queue.onSubmittedWorkDone();
    }
    const err=await device.popErrorScope();
    if(err)throw Error(err.message);
    await result.mapAsync(GPUMapMode.READ);
    const actual=new Float32Array(result.getMappedRange());
    function difference(expected){
      let peak=0,sum=0;
      for(const v of order){
        const i=4*v;
        const mm=Math.hypot(...[0,1,2].map(j=>actual[i+j]-expected[i+j]))*1000;
        if(!Number.isFinite(mm))throw Error("Non-finite displacement");
        peak=Math.max(peak,mm);sum+=mm*mm;
      }
      return [Math.sqrt(sum/order.length),peak].map(v=>+v.toFixed(6));
    }
    const stats=a=>[.5,.95].map(f=>a.sort((x,y)=>x-y)[Math.ceil(f*a.length)-1]??null);
    const data={active:order.length,dispatches:count*sweeps,gpuMs:stats(gpu),encodeMs:stats(cpu),
      coloredMm:difference(reference),productionMm:difference(production),motionMm:difference(start)};
    result.unmap();
    query?.destroy();allocated.forEach(b=>b.destroy());
    return data;
  };
  return [adapter.info.vendor,adapter.info.architecture,timing?"GPU timestamps":"CPU submission only"];
}

(async()=>{
  const browser=await chromium.launch({channel:"chrome",headless:true});
  try{
    const page=await browser.newPage();
    await page.goto(pathToFileURL("preview/README.md").href);
    console.log(browser.version(),await page.evaluate(createProbe,readFileSync("preview/solve.wgsl","utf8")));
    for(const mode of ["roll","pull"])for(const tick of [24,60,90]){
      const name=mode+"-"+tick;
      const stats=await page.evaluate(data=>window.benchmark(data),readFileSync("target/"+name+".probe").toString("base64"));
      console.log(name,JSON.stringify(stats));
      if(stats.coloredMm[1]>.05||stats.motionMm[1]===0)process.exitCode=1;
    }
  }finally{await browser.close();}
})().catch(err=>{console.error(err);process.exitCode=1;});
