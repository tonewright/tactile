// SPDX-License-Identifier: GPL-3.0-or-later
// Runs entirely inside the motion worker. One queue submission and one
// readback for all moving pieces of the same knit, including every sweep.
async function createCompute(source){
  const adapter=await navigator.gpu?.requestAdapter({powerPreference:"high-performance"});
  if(!adapter)throw Error("No WebGPU adapter");
  const timing=adapter.features.has("timestamp-query");
  const device=await adapter.requestDevice({requiredFeatures:timing?["timestamp-query"]:[]});
  let failure=null;
  device.lost.then(info=>failure=Error(info.message||"GPU device lost"));
  device.onuncapturederror=e=>failure=e.error;
  const module=device.createShaderModule({code:source});
  const layout=device.createBindGroupLayout({entries:Array.from({length:7},(_,binding)=>({
    binding,visibility:GPUShaderStage.COMPUTE,
    buffer:{type:binding===0?"uniform":binding===1?"storage":"read-only-storage",hasDynamicOffset:!binding}
  }))});
  const pipeline=await device.createComputePipelineAsync({
    layout:device.createPipelineLayout({bindGroupLayouts:[layout]}),compute:{module,entryPoint:"sweep"}
  });
  const U=GPUBufferUsage,stride=Math.max(64,device.limits.minUniformBufferOffsetAlignment);
  const querySet=timing?device.createQuerySet({type:"timestamp",count:2}):null;
  const resolved=timing?device.createBuffer({size:16,usage:U.QUERY_RESOLVE|U.COPY_SRC}):null;
  const buffers=[],usage=[U.UNIFORM,U.STORAGE|U.COPY_SRC,...Array(5).fill(U.STORAGE),U.MAP_READ];
  let bind=null,topology="",order,params,words,ticket=0;
  function reserve(i,size){
    if(buffers[i]?.size>=size)return;
    const capacity=2**Math.ceil(Math.log2(Math.max(128,size)));
    if(i>0&&i<7&&capacity>device.limits.maxStorageBufferBindingSize)throw Error("GPU batch too large");
    buffers[i]?.destroy();
    buffers[i]=device.createBuffer({size:capacity,usage:usage[i]|U.COPY_DST});
    if(i===6)order=new Uint32Array(capacity/4);
    if(i===0){
      params=new Float32Array(capacity/4);
      words=new Uint32Array(params.buffer);
    }
    bind=null;
  }
  async function solve(pieces,overlap){
    const start=performance.now(),batch=[];
    let np=0,nv=0,nf=0,nb=0,nc=0,colors=0,upload=0,ok=false;
    const stats={};
    try{
      for(const p of pieces){
        const {sim}=p;
        const ptr=sim.prepare_compute(np,nv,nf,nb,nc);
        if(!ptr){p.moving=0;continue;}
        const mem=sim.memory.buffer,a=new Uint32Array(mem,ptr,15);
        batch.push({p,a,mem,base:np,output:a[14],count:a[1],cursor:0,order:new Uint32Array(mem,a[10],a[3]),groups:new Uint32Array(mem,a[11],a[12])});
        np+=a[1];nv+=a[3];nf+=a[5];nb+=a[7];nc+=a[9];colors=Math.max(colors,a[12]);
      }
      if(failure)throw failure;
      stats.pieces=batch.length;
      stats.prepare=performance.now()-start;
      if(!nv){ok=true;return stats;}
      const bytes=np*16;
      [stride*colors,bytes,nv*128,nf*48,nb*8,nc*80,(nv+colors)*4,bytes+16].forEach((size,i)=>reserve(i,size));
      if(!bind)bind=device.createBindGroup({layout,entries:buffers.slice(0,7).map((buffer,binding)=>({
        binding,resource:binding?{buffer}:{buffer,size:64}
      }))});
      const signature=batch.map(({p,a})=>[p.index,a[1],a[5],a[7]].join(",")).join("/");
      const sizes=[16,128,48,8,80];
      for(let i=0;i<5;i++){
        if((i===2||i===3)&&signature===topology)continue;
        let offset=0;
        for(const {a,mem} of batch){
          const size=a[i*2+1]*sizes[i];
          if(size)device.queue.writeBuffer(buffers[i+1],offset,mem,a[i*2],size);
          offset+=size;
        }
        upload+=offset;
      }
      topology=signature;
      const first=batch[0],knit=new Float32Array(first.mem,first.a[13],12);
      // A stale or zeroed readback can contain finite, plausible coordinates.
      // Check a write marker as well as validating the actual positions.
      ticket=ticket%0xffffff+1;
      const awake=batch.find(part=>part.a[3]);
      const marker=4*new Float32Array(awake.mem,awake.a[2],32)[29]+3;
      let cursor=0,large=0;
      for(let g=0;g<colors;g++){
        const at=g*stride/4,begin=cursor;
        for(const part of batch){
          const n=part.groups[g];
          if(!n)continue;
          order.set(part.order.subarray(part.cursor,part.cursor+n),cursor);
          part.cursor+=n;cursor+=n;
        }
        params.set(knit,at);params[at+10]=ticket;
        words[at+12]=begin;words[at+13]=cursor-begin;words[at+14]=1;words[at+15]=0;
        if(cursor-begin>64)large=g+1;
        order[nv+g]=cursor;
      }
      const groups=large+(large<colors?1:0);
      if(large<colors){
        const at=large*stride/4;
        words[at+13]=nv+large;words[at+15]=colors-large;
      }
      device.queue.writeBuffer(buffers[6],0,order.buffer,0,(nv+colors)*4);
      device.queue.writeBuffer(buffers[0],0,params.buffer,0,stride*groups);
      stats.upload=(upload+(nv+colors)*4+stride*groups)/1024;
      const encoder=device.createCommandEncoder();
      const pass=encoder.beginComputePass(timing?{timestampWrites:{
        querySet,beginningOfPassWriteIndex:0,endOfPassWriteIndex:1
      }}:{});
      pass.setPipeline(pipeline);
      for(let i=0;i<knit[9];i++)for(let g=0;g<groups;g++){
        pass.setBindGroup(0,bind,[g*stride]);
        pass.dispatchWorkgroups(g===large?1:Math.ceil(words[g*stride/4+13]/64));
      }
      pass.end();
      const read=buffers[7];
      encoder.copyBufferToBuffer(buffers[1],0,read,0,bytes);
      if(timing){
        encoder.resolveQuerySet(querySet,0,2,resolved,0);
        encoder.copyBufferToBuffer(resolved,0,read,bytes,16);
      }
      device.queue.submit([encoder.finish()]);
      const submit=performance.now();
      stats.encode=submit-start-stats.prepare;
      stats.dispatches=groups*knit[9];
      const ready=read.mapAsync(GPUMapMode.READ,0,bytes+16);
      // The previous pose is immutable through submission. While the GPU
      // solves, map that pose and rebuild its visible normals on this worker.
      overlap();
      await ready;
      try{
        stats.wait=performance.now()-submit;
        if(failure)throw failure;
        const mapped=read.getMappedRange(0,bytes+16);
        if(new Float32Array(mapped)[marker]!==ticket)throw Error("Stale GPU pose");
        if(timing){
          const [a,b]=new BigUint64Array(mapped,bytes,2);
          stats.kernel=Number(b-a)/1e6;
        }
        // Pose mapping may grow Wasm memory, invalidating earlier views.
        for(const {p,output,count,base} of batch){
          new Float32Array(p.sim.memory.buffer,output,4*count).set(new Float32Array(mapped,16*base,4*count));
        }
        ok=true;
      }finally{read.unmap();}
    }finally{
      // Even if submission fails, finish each prediction exactly once.
      let rejected=false;
      for(const {p} of batch){
        const count=p.sim.complete_compute(ok);
        if(count<0)rejected=true;
        p.moving=count<0?-1-count:count;
      }
      if(ok&&rejected)throw Error("Invalid GPU pose");
    }
    stats.post=performance.now()-start-stats.prepare-stats.encode-stats.wait;
    return stats;
  }
  return {solve,invalidate(){topology="";},close(){device.destroy();},adapter:adapter.info?.architecture};
}
