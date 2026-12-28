// Match tactile_touch::PINCH when converting newtons to the Wasm pressure ratio.
const PINCH_N=10;

// The clock worker owns one piece. A fitted pair has one additional
// worker, driven by the same batches, with no timer of its own.
function motionWorker(){
  const period=1000/120;
  const LIFT_TICKS=24,DRAG_TICKS=90,RELEASE_TICK=164;
  let piece,port,running=false,epoch=0,serial=0,primary=0,timer=null,next=0,ticks=0,skipped=0,paused=false;
  let lastSolve=0,completed=0,dirty=false,waiting=null,late=false,remoteActive=false,remoteDirty=false;
  const free=[0,1],pools=[[],[]],inbox=[],commands=[];
  function make(module,input,index){
    const sim=new WebAssembly.Instance(module).exports;
    let mesh=null,held=null,moving=0,changed=false,first=false;
    if(input){
      const {bytes}=input,ptr=sim.reserve(bytes.length/4);
      if(!ptr)throw Error("Specimen exceeds the lab limit");
      new Uint8Array(sim.memory.buffer,ptr,bytes.length).set(bytes);
      mesh=fittedStream(sim,input.mesh);
    }
    function release(){
      if(!held)return;
      sim.release();moving=1;held=null;
    }
    function control(m){
      if(m.reset){
        held=null;
        if(!m.refit)sim.again();
        else if(mesh){
          if(!sim.dress(m.fine,m.grip,m.profile))throw Error("Unable to fit stocking");
          if(m.rip&&!sim.breakable())throw Error("Unable to enable knit fracture");
        }else sim.reset(m.fine,m.grip);
        mesh?.repair();
        if(mesh)mesh.stream.topology(null);
        moving=0;changed=true;
      }else if(m.grab){
        release();
        const hit=m.index===index?m:m.mate;
        if(hit?.index!==index)return;
        if(!(m.local?sim.pinch_local:m.roll?sim.roll_cuff:sim.grab)(hit.vertex,m.force))return;
        first=true;
        held={by:hit.by,frame:0};
      }else if(m.drag&&held){
        sim.drag(...m.drag);held.dragged=true;
      }else if(m.release&&held){
        if(held.dragged)held.ending=true;
        else release();
      }
    }
    function advance(n,actions,slot){
      for(const m of actions)control(m);
      let solve=0;
      for(let i=0;i<n&&(moving||held);i++){
        if(held?.by){
          const f=held.frame++;
          if(f<DRAG_TICKS)sim.drag(...held.by.map((x,j)=>j===1&&f>=LIFT_TICKS?0:x));
          if(f===RELEASE_TICK)release();
        }
        const start=performance.now();
        moving=sim.tick();
        solve=performance.now()-start;
        changed=true;
        if(held?.ending)release();
        if(held)held.dragged=false;
      }
      const result={moving,held:!!held,slip:held?sim.slip():0,solve,map:0,changed};
      if(!changed||!slot)return result;
      const start=performance.now(),count=mesh?mesh.points.length:3*sim.rows()*sim.around();
      const points=slot.points??=new Float32Array(count);
      const pose={index,points};
      const countSkin=sim.indent_count()*2;
      if(countSkin){
        if(!slot.skin||slot.skin.length!==countSkin)slot.skin=new Float32Array(countSkin);
        slot.skin.set(new Float32Array(sim.memory.buffer,sim.indents(),countSkin));
        pose.skin=slot.skin;
      }else slot.skin=null;
      if(mesh){
        pose.fracture=mesh.fracture();
        if(pose.fracture){
          pose.fracture.first=first;
          first=false;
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
      }else{
        const at=sim.positions();
        points.set(new Float32Array(sim.memory.buffer,at,count));
      }
      result.map=performance.now()-start;
      changed=result.changed=false;
      result.pose=pose;
      return result;
    }
    return advance;
  }

  function buffers(slot){
    if(!slot?.points)return [];
    const list=[slot.points.buffer];
    if(slot.vertices)list.push(slot.vertices.buffer);
    if(slot.skin)list.push(slot.skin.buffer);
    return list;
  }
  function batch(n){
    // If both publications are with the renderer, keep stepping and
    // accumulate splits. The next free slot receives the complete pose.
    const id=free.pop(),pool=pools[id];
    const work={n,id,start:performance.now()};
    const needsOther=port&&(remoteActive||remoteDirty||
      commands.some(m=>m.reset||(m.grab&&(m.index===1||m.mate))));
    if(needsOther){
      const slot=pool?(pool[1]??={}):null;
      port.postMessage({n,actions:commands,slot},buffers(slot));
      waiting=work;
    }
    work.local=piece(n,commands,pool?(pool[0]??={}):null);
    commands.length=0;
    if(!waiting)finish(work);
  }
  function finish({n,id,local,start},remote){
    const active=local.moving+(remote?.moving??0);
    const held=local.held||!!remote?.held;
    remoteActive=!!(remote?.moving||remote?.held);
    remoteDirty=!!remote?.changed;
    running=!!(held||active);
    if(!running)stop();
    if(n){
      ticks+=n;
      lastSolve=Math.max(local.solve,remote?.solve??0);
      completed=performance.now();
    }
    dirty=id===undefined;
    if(dirty)return;
    const poses=[local.pose,remote?.pose].filter(Boolean);
    const reuse=poses.map(({index,points,vertices,skin})=>({index,points,vertices,skin}));
    const stamp=performance.timeOrigin+performance.now();
    const slip=(primary?remote:local)?.slip??0;
    postMessage({id,poses,reuse,epoch,serial,active,held,slip,solve:lastSolve,
      map:Math.max(local.map,remote?.map??0),work:performance.now()-start,ticks,skipped,stamp,completed},
      reuse.flatMap(buffers));
  }
  function wake(){
    if(paused||timer!==null||late)return;
    next=performance.now()+period;
    timer=setTimeout(run,period);
  }
  function run(){
    timer=null;
    if(waiting){late=true;return;}
    const now=performance.now();
    const due=1+Math.max(0,Math.floor((now-next)/period));
    const n=Math.min(2,due);
    skipped+=due-n;
    next+=due*period;
    timer=setTimeout(run,Math.max(0,next-now));
    batch(n);
  }
  function stop(){
    late=false;clearTimeout(timer);timer=null;
  }
  function enqueue(queue,m){
    const last=queue.at(-1);
    if(m.drag&&last?.drag){
      for(let i=0;i<3;i++)last.drag[i]+=m.drag[i];
    }else queue.push(m);
  }
  function handle(m){
    if(m.init){
      piece=make(m.init,m.inputs[0],m.helper?1:0);
      port=m.port;
      if(m.helper){
        port.onmessage=({data:{n,actions,slot}})=>{
          const result=piece(n,actions,slot);
          // Keep the transferred slot when this piece has no new pose.
          if(slot&&!result.pose)result.unused=slot;
          port.postMessage(result,buffers(slot));
        };
      }else if(port){
        port.onmessage=({data})=>{
          const work=waiting;
          waiting=null;
          if(data.unused)pools[work.id][1]=data.unused;
          finish(work,data);
          while(inbox.length&&!waiting)handle(inbox.shift());
          if(late&&!waiting){late=false;run();}
        };
      }
    }else if(m.recycle){
      for(const slot of m.recycle)pools[m.id][slot.index]=slot;
      free.push(m.id);
      if(dirty&&!commands.length)batch(0);
    }else if(m.reset){
      stop();epoch=m.epoch;
      ticks=skipped=lastSolve=completed=0;
      commands.length=0;commands.push(m);
      batch(0);
    }else if(m.hidden!==undefined){
      paused=m.hidden;
      if(paused)stop();
      else if(commands.length||remoteActive||running)wake();
    }else{
      if(m.grab){primary=m.index;serial=m.serial;}
      enqueue(commands,m);
      wake();
    }
  }
  // Only one batch can be in flight. A reset is ordered after its
  // response, and pointer motion coalesces between grip transitions.
  self.onmessage=({data})=>{
    if(!waiting)return handle(data);
    enqueue(inbox,data);
  };
}

function motion(module,inputs,tick,receive){
  const source=typeof fittedStream==="function"?
    [`const SUPPORT_BINDING=${SUPPORT_BINDING};`,faceIndex,vertexStream,fittedStream].join("\n"):"";
  const url=URL.createObjectURL(new Blob([source,"\n(",motionWorker.toString(),")()"],{type:"text/javascript"}));
  const workers=[];
  try{
    for(let i=0;i<inputs.length;i++)workers.push(new Worker(url,{name:"Tactile 120 Hz "+i}));
  }finally{URL.revokeObjectURL(url);}
  const worker=workers[0];
  const ports=workers.length===2?new MessageChannel():null;
  workers.forEach((lane,i)=>{
    lane.onerror=e=>{
      $("state").textContent="Unavailable";
      $("tip").textContent=e.message;
      for(const w of workers)w.terminate();
    };
    const port=i?ports.port2:ports?.port1;
    lane.postMessage({init:module,inputs:[inputs[i]],helper:i===1,port},port?[port]:[]);
  });
  let epoch=0,serial=0,baseline=null;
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
    grab(index,vertex,force,local,by,mate,roll){
      send({grab:true,serial:++serial,index,vertex,force,local,by,mate,roll});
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
          if(slot.skin)buffers.push(slot.skin.buffer);
        }
        worker.postMessage({id:frame.id,recycle:frame.reuse},buffers);
      }
      queue.length=0;
      if(!latest)return null;
      const {ticks,skipped,solve,map,work,stamp,active,completed}=latest;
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
      if(window.tactileSample)window.tactileSample({epoch,ticks,skipped,completed,solve,map,work,age:performance.timeOrigin+performance.now()-stamp});
      latest.current=latest.serial===serial;
      return latest;
    }
  };
}
