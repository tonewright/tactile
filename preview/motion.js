// The worker owns both garments. Nothing in this function reads the DOM or WebGL.
function motionWorker(){
  const period=1000/120;
  let pieces=[],epoch=0,held=null,timer=null,next=0,ticks=0,skipped=0,paused=false;
  let lastSolve=0,dirty=false,serial=0;
  // Two reusable publications bound work in flight. If the host stalls,
  // keep stepping and defer mapping. Splits accumulate in the garment.
  const free=[0,1],pools=[[],[]];

  function make(module,input){
    const sim=new WebAssembly.Instance(module).exports;
    let mesh=null;
    if(input){
      const {bytes}=input,ptr=sim.reserve(bytes.length/4);
      if(!ptr)throw Error("Specimen exceeds the lab limit");
      new Uint8Array(sim.memory.buffer,ptr,bytes.length).set(bytes);
      mesh=fittedStream(sim,input.mesh);
    }
    return {sim,mesh};
  }
  function publish(){
    if(!dirty||!free.length)return;
    const start=performance.now(),id=free.pop(),pool=pools[id],poses=[],transfer=[];
    let active=0;
    for(const [index,p] of pieces.entries()){
      active+=p.moving;
      if(!p.changed)continue;
      const {sim,mesh}=p;
      const count=mesh?mesh.points.length:3*sim.rows()*sim.around();
      const slot=pool[index]??={points:new Float32Array(count)};
      const {points}=slot;
      const pose={index,points};
      if(mesh){
        pose.fracture=mesh.fracture();
        if(pose.fracture){
          pose.fracture.first=p.first;
          p.first=false;
        }
        mesh.update();
        points.set(mesh.points);
        const {data,ranges}=mesh.stream;
        const vertices=slot.vertices??=new Float32Array(data.length);
        for(let i=0;i<ranges.length;i+=2){
          const from=ranges[i];
          vertices.set(data.subarray(from,from+ranges[i+1]),from);
        }
        pose.vertices=vertices;pose.ranges=ranges;
        transfer.push(vertices.buffer);
      }else{
        const at=sim.positions();
        points.set(new Float32Array(sim.memory.buffer,at,count));
      }
      poses.push(pose);transfer.push(points.buffer);
      p.changed=false;
    }
    // Only the buffers used in this packet change hands.
    const reuse=poses.map(({index,points,vertices})=>({index,points,vertices}));
    const stamp=performance.timeOrigin+performance.now();
    postMessage({id,poses,reuse,epoch,serial,active,held:!!held,slip:held?.part.sim.slip()??0,
      solve:lastSolve,map:performance.now()-start,ticks,skipped,stamp},transfer);
    dirty=false;
  }
  function release(){
    if(!held)return;
    held.part.sim.release();
    held.part.moving=1;
    held=null;
  }
  function step(){
    if(held?.demo){
      const d=held.demo,f=d.frame++;
      if(f<90)held.part.sim.drag(...d.by.map((x,i)=>i===1&&f>=24?0:x));
      if(f===164)release();
    }
    const start=performance.now();
    for(const p of pieces){
      if(!p.moving&&p!==held?.part)continue;
      p.moving=p.sim.tick();
      p.changed=true;
    }
    if(held?.ending)release();
    if(held)held.dragged=false;
    ticks++;dirty=true;lastSolve=performance.now()-start;
  }
  function wake(){
    if(paused||timer!==null)return;
    next=performance.now()+period;
    timer=setTimeout(run,period);
  }
  function run(){
    timer=null;
    const now=performance.now();
    // Bound recovery after a stall. Never feed an oversized dt to the material.
    const due=1+Math.max(0,Math.floor((now-next)/period));
    const n=Math.min(2,due);
    skipped+=due-n;
    next+=due*period;
    // Arm before the solve so the browser's nested timer floor does
    // not add a mandatory sleep after a long solve.
    timer=setTimeout(run,Math.max(0,next-now));
    for(let i=0;i<n;i++)step();
    if(!held&&!pieces.some(p=>p.moving))stop();
    publish();
  }
  function stop(){
    clearTimeout(timer);
    timer=null;
  }
  self.onmessage=({data:m})=>{
    if(m.init){
      pieces=m.inputs.map(input=>make(m.init,input));
    }else if(m.recycle){
      for(const slot of m.recycle)pools[m.id][slot.index]=slot;
      free.push(m.id);
      publish();
    }else if(m.reset){
      stop();held=null;epoch=m.epoch;
      ticks=skipped=lastSolve=0;
      for(const p of pieces){
        const {sim,mesh}=p;
        if(!m.refit)sim.again();
        else if(mesh){
          if(!sim.dress(m.fine,m.grip,m.profile))throw Error("Unable to fit stocking");
          if(m.rip&&!sim.breakable())throw Error("Unable to enable knit fracture");
        }else sim.reset(m.fine,m.grip);
        mesh?.repair();
        if(mesh)mesh.stream.topology(null);
        p.moving=0;p.changed=true;
      }
      dirty=true;publish();
    }else if(m.grab){
      release();
      const part=pieces[m.index],sim=part.sim;
      serial=m.serial;
      if(!(m.local?sim.pinch_local:sim.grab)(m.vertex,m.force)){
        dirty=true;publish();
        if(pieces.some(p=>p.moving))wake();
        return;
      }
      part.first=true;
      held={part,demo:m.by?{by:m.by,frame:0}:null};
      wake();
    }else if(m.drag&&held){
      held.part.sim.drag(...m.drag);held.dragged=true;
    }else if(m.release&&held){
      // A quick drag and pointer-up can arrive between adjacent ticks.
      if(held.dragged)held.ending=true;
      else release();
      wake();
    }else if(m.hidden!==undefined){
      paused=m.hidden;
      if(paused)stop();
      else if(held||pieces.some(p=>p.moving))wake();
    }
  };
}

function motion(module,inputs,tick,receive){
  const source=typeof fittedStream==="function"?[faceIndex,vertexStream,fittedStream].join("\n"):"";
  const url=URL.createObjectURL(new Blob([source,"\n(",motionWorker.toString(),")()"],{type:"text/javascript"}));
  let worker;
  try{worker=new Worker(url,{name:"Tactile 120 Hz"});}
  finally{URL.revokeObjectURL(url);}
  worker.onerror=e=>{
    $("state").textContent="Unavailable";
    $("tip").textContent=e.message;
    worker.terminate();
  };
  worker.postMessage({init:module,inputs});
  let epoch=0,serial=0;
  const queue=[];
  const send=m=>worker.postMessage(m);
  document.addEventListener("visibilitychange",()=>send({hidden:document.hidden}));
  let scheduled=false;
  function request(){
    if(!scheduled){scheduled=true;requestAnimationFrame(tick);}
  }
  worker.onmessage=({data})=>{queue.push(data);request();};
  return {
    request,
    reset(refit,profile=0,rip=false){
      send({reset:true,refit:!epoch||!!refit,epoch:++epoch,profile,rip,fine:+$("fine").checked,grip:+$("friction").value});
    },
    grab(index,vertex,force,local,by){
      send({grab:true,serial:++serial,index,vertex,force,local,by});
    },
    drag(...drag){send({drag});},
    release(){send({release:true});},
    poll(){
      scheduled=false;
      let latest=null;
      for(const frame of queue){
        if(frame.epoch===epoch){
          for(const pose of frame.poses){
            // A complete later refresh supersedes a dense upload. Always
            // apply edits and partial ranges in publication order.
            const next=queue.at(-1);
            if(next!==frame&&!pose.fracture&&next.poses.some(p=>p.index===pose.index&&
              (!p.vertices||p.ranges[1]===p.vertices.length)))continue;
            receive(pose);
          }
          latest=frame;
        }
        const buffers=[];
        for(const slot of frame.reuse){
          buffers.push(slot.points.buffer);
          if(slot.vertices)buffers.push(slot.vertices.buffer);
        }
        worker.postMessage({id:frame.id,recycle:frame.reuse},buffers);
      }
      queue.length=0;
      if(!latest)return null;
      const {ticks,skipped,solve,map,stamp,active}=latest;
      $("ms").textContent=ticks?solve.toFixed(2)+" ms":"—";
      $("active").textContent=active.toLocaleString();
      if(window.tactileSample)window.tactileSample({epoch,ticks,skipped,solve,map,age:performance.timeOrigin+performance.now()-stamp});
      latest.current=latest.serial===serial;
      return latest;
    }
  };
}
