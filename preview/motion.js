// The worker owns both garments. Nothing in this function reads the DOM or WebGL.
function motionWorker(){
  const period=1000/120;
  let pieces=[],epoch=0,held=null,timer=null,next=0,ticks=0,skipped=0,paused=false;
  let lastSolve=0,dirty=false,serial=0;
  // Two reusable publications bound work in flight. If the host stalls,
  // keep stepping and defer mapping. Splits accumulate in the garment.
  const free=[0,1],pools=[[],[]];

  let gpu=null,shader,busy=false,late=false,stats=null;
  const inbox=[];
  self.onunhandledrejection=e=>{throw e.reason;};
  // Queue input and refits until readback has committed.
  function drain(){
    busy=false;
    while(inbox.length&&!busy)handle(inbox.shift());
    if(late&&!busy){late=false;run();}
  }
  function backend(error){
    if(error){gpu?.close();gpu=null;}
    postMessage({backend:gpu?"WebGPU":"CPU",reason:error?.message,adapter:gpu?.adapter});
  }
  function make(module,input,index){
    const sim=new WebAssembly.Instance(module).exports;
    let mesh=null;
    if(input){
      const {bytes}=input,ptr=sim.reserve(bytes.length/4);
      if(!ptr)throw Error("Specimen exceeds the lab limit");
      new Uint8Array(sim.memory.buffer,ptr,bytes.length).set(bytes);
      mesh=fittedStream(sim,input.mesh);
    }
    return {sim,mesh,index};
  }
  let deferred=null,lastMap=0,lastSent=0;
  function snapshot(){
    return {epoch,serial,completed:performance.now(),held:!!held,slip:held?.part.sim.slip()??0,stats,solve:lastSolve,ticks,skipped};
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
    lastMap=performance.now()-start;
    postMessage({id,poses,reuse,...(deferred??snapshot()),active,map:lastMap,stamp},transfer);
    deferred=null;lastSent=ticks;
    dirty=false;
  }
  function release(){
    if(!held)return;
    if(held.mate){
      held.mate.part.sim.release();
      held.mate.part.moving=1;
    }
    held.part.sim.release();
    held.part.moving=1;
    held=null;
  }
  function step(){
    if(held?.demo){
      const d=held.demo,f=d.frame++;
      if(f<90)held.part.sim.drag(...d.by.map((x,i)=>i===1&&f>=24?0:x));
      if(f<90&&held.mate)held.mate.part.sim.drag(...held.mate.by.map((x,i)=>i===1&&f>=24?0:x));
      if(f===164)release();
    }
    const start=performance.now();
    const active=pieces.filter(p=>p.moving||p===held?.part||p===held?.mate?.part);
    stats=null;
    if(gpu)return gpu.solve(active,()=>{if(deferred)publish();}).then(result=>{stats=result;},backend).then(()=>{
      deferred=null;
      for(const p of active)p.changed=true;
      finish(start);
    });
    for(const p of active){
      p.moving=p.sim.tick();
      p.changed=true;
    }
    finish(start);
  }
  function finish(start){
    if(held?.ending)release();
    if(held)held.dragged=false;
    ticks++;dirty=true;lastSolve=performance.now()-start;
  }
  function wake(){
    if(paused||late||timer!==null)return;
    next=performance.now()+period;
    timer=setTimeout(run,period);
  }
  function run(){
    timer=null;
    if(busy){late=true;return;}
    const now=performance.now();
    // Bound recovery after a stall. Never feed an oversized dt to the material.
    const due=1+Math.max(0,Math.floor((now-next)/period));
    const n=Math.min(2,due);
    skipped+=due-n;
    next+=due*period;
    // Arm before the solve so the browser's nested timer floor does
    // not add a mandatory sleep after a long solve.
    timer=setTimeout(run,Math.max(0,next-now));
    if(gpu){
      busy=true;
      step().then(()=>n===2?step():null).then(()=>{present();drain();});
    }else{
      for(let i=0;i<n;i++)step();
      present();
    }
  }
  function present(){
    if(!held&&!pieces.some(p=>p.moving))stop();
    // Publish immediately when there is time. Otherwise overlap with
    // the following submission. A final settled pose is always flushed.
    const now=performance.now();
    // Under sustained pressure allow one missed publication before
    // mapping again. Topology changes accumulate until the next packet.
    if(gpu&&(late||timer!==null)&&now>=next+2&&ticks-lastSent<2)return;
    if(gpu&&free.length&&(late||timer!==null)&&now+lastMap>=next)deferred=snapshot();
    else publish();
  }
  function stop(){
    late=false;clearTimeout(timer);
    timer=null;
  }
  self.onmessage=({data})=>{
    if(!busy)return handle(data);
    const previous=inbox.at(-1);
    if(data.drag&&previous?.drag){
      for(let i=0;i<3;i++)previous.drag[i]+=data.drag[i];
    }else inbox.push(data);
  };
  function handle(m){
    if(m.init){
      shader=m.shader;
      pieces=m.inputs.map((input,i)=>make(m.init,input,i));
    }else if(m.recycle){
      for(const slot of m.recycle)pools[m.id][slot.index]=slot;
      free.push(m.id);
      if(!deferred&&(!gpu||(!late&&timer===null)))publish();
    }else if(m.reset){
      stop();held=deferred=null;epoch=m.epoch;lastSent=lastMap=0;
      ticks=skipped=lastSolve=0;stats=null;
      gpu?.invalidate();
      if(gpu&&!m.gpu){gpu.close();gpu=null;backend();}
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
      dirty=true;
      if(m.gpu&&!gpu){
        busy=true;
        createCompute(shader).then(result=>{gpu=result;backend();},backend).then(()=>{publish();drain();});
      }else publish();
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
      if(m.mate){
        const mate=pieces[m.mate.index];
        if((m.local?mate.sim.pinch_local:mate.sim.grab)(m.mate.vertex,m.force)){
          mate.first=true;
          held.mate={part:mate,by:m.mate.by};
        }
      }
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
      if(paused){stop();publish();}
      else if(held||pieces.some(p=>p.moving))wake();
    }
  };
}

function motion(module,inputs,tick,receive){
  const source=typeof fittedStream==="function"?[faceIndex,vertexStream,fittedStream].join("\n"):"";
  const url=URL.createObjectURL(new Blob([createCompute.toString(),"\n",source,"\n(",motionWorker.toString(),")()"],{type:"text/javascript"}));
  let worker;
  try{worker=new Worker(url,{name:"Tactile 120 Hz"});}
  finally{URL.revokeObjectURL(url);}
  worker.onerror=e=>{
    $("state").textContent="Unavailable";
    $("tip").textContent=e.message;
    worker.terminate();
  };
  worker.postMessage({init:module,inputs,shader:computeSource});
  let epoch=0,serial=0,baseline=null;
  const queue=[];
  const send=m=>worker.postMessage(m);
  document.addEventListener("visibilitychange",()=>send({hidden:document.hidden}));
  let scheduled=false;
  function request(){
    if(!scheduled){scheduled=true;requestAnimationFrame(tick);}
  }
  worker.onmessage=({data})=>{
    if(data.backend){
      $("backend").textContent=data.reason?"CPU fallback":data.backend;
      $("backend").title=data.reason||data.adapter||"";
      if(data.reason)$("compute").checked=false;
    }else{queue.push(data);request();}
  };
  return {
    request,
    reset(refit,profile=0,rip=false){
      send({reset:true,gpu:$("compute").checked,refit:!epoch||!!refit,epoch:++epoch,profile,rip,fine:+$("fine").checked,grip:+$("friction").value});
    },
    grab(index,vertex,force,local,by,mate){
      send({grab:true,serial:++serial,index,vertex,force,local,by,mate});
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
      const {ticks,skipped,solve,map,stamp,active,completed}=latest;
      if(!ticks||!baseline||baseline.epoch!==epoch||completed-baseline.completed>1000){
        baseline=ticks?{epoch,ticks,completed}:null;
        $("rate").textContent="Tick time";
      }else if(completed-baseline.completed>=250){
        const hz=Math.round(1000*(ticks-baseline.ticks)/(completed-baseline.completed));
        $("rate").textContent=hz+" Hz";
        $("rate").title=skipped+" dropped ticks since reset · 120 Hz target";
        baseline={epoch,ticks,completed};
      }
      $("ms").textContent=ticks?solve.toFixed(2)+" ms":"—";
      $("active").textContent=active.toLocaleString();
      if(window.tactileSample)window.tactileSample({epoch,ticks,skipped,completed,solve,map,...latest.stats,age:performance.timeOrigin+performance.now()-stamp});
      latest.current=latest.serial===serial;
      return latest;
    }
  };
}
