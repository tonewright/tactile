// SPDX-License-Identifier: GPL-3.0-or-later
// Compiled into the offline page. One worker serializes all edits, including clears.
// Each leg owns a separate instance and never shares the motion solver's memory.
function damageWorker(){
  const legs=[];
  self.onmessage=({data})=>{
    const {index,epoch,mesh,module,mark}=data;
    try{
      if(data.clear){
        for(const leg of legs)leg?.mend();
        return;
      }
      if(mesh){
        const sim=new WebAssembly.Instance(module).exports;
        const {rest,uv,faces}=mesh;
        const ptr=sim.reserve(rest.length+uv.length+faces.length);
        if(!ptr)throw Error("Surface exceeds the worker limit");
        const floats=new Float32Array(sim.memory.buffer,ptr,rest.length+uv.length);
        floats.set(rest);floats.set(uv,rest.length);
        new Uint32Array(sim.memory.buffer,ptr+floats.byteLength,faces.length).set(faces);
        const start=performance.now(),side=sim.prepare_tears(rest.length/3);
        if(!side)throw Error("Unable to trace this surface");
        legs[index]=sim;
        self.postMessage({index,side,fit:performance.now()-start});
        return;
      }
      const sim=legs[index],start=performance.now();
      const ptr=sim.tear(...mark.at,mark.hole,mark.up,mark.down,mark.rungs,mark.seed);
      if(!ptr){self.postMessage({index,epoch,empty:true});return;}
      const header=new DataView(sim.memory.buffer,ptr,16);
      const [x,y,w,h]=[0,4,8,12].map(i=>header.getUint32(i,true));
      const pixels=new Uint8Array(sim.memory.buffer,ptr+16,w*h*4).slice();
      self.postMessage({index,epoch,x,y,w,h,pixels,ms:performance.now()-start},[pixels.buffer]);
    }catch(error){self.postMessage({error:error.message});}
  };
}

// A triangle hit on the posed surface gives an anchor on the rest surface.
// Unlike a UV coordinate, it keeps its meaning at an island boundary.
function tearHit(parts,x,z,angle){
  let depth=-Infinity,hit=null;
  const c=Math.cos(angle),s=Math.sin(angle);
  for(const part of parts){
    const {rest,posed,skin,intact,binding}=part.surface;
    // The leg blocks a grab through an opening. Compare the support
    // and cloth in the same rotated frame used by the depth pass.
    for(const support of part.splits?[true,false]:[false]){
      const p=support?skin:posed,faces=support?intact:part.surface.faces;
      for(let i=0;i<faces.length;i+=3){
        const a=3*faces[i],b=3*faces[i+1],d=3*faces[i+2];
        const az=p[a+2],bz=p[b+2],dz=p[d+2];
        if(z<Math.min(az,bz,dz)||z>Math.max(az,bz,dz))continue;
        const ax=p[a]*c-p[a+1]*s,bx=p[b]*c-p[b+1]*s,dx=p[d]*c-p[d+1]*s;
        const det=(bx-ax)*(dz-az)-(dx-ax)*(bz-az);
        if(Math.abs(det)<1e-12)continue;
        const v=((x-ax)*(dz-az)-(dx-ax)*(z-az))/det;
        const w=((bx-ax)*(z-az)-(x-ax)*(bz-az))/det,u=1-v-w;
        if(u<0||v<0||w<0)continue;
        const interpolate=(q,k)=>q[a+k]*u+q[b+k]*v+q[d+k]*w;
        const y=interpolate(p,0)*s+interpolate(p,1)*c;
        if(y<=depth)continue;
        depth=y;
        const vertex=binding[(u>=v&&u>=w?a:v>=w?b:d)/3];
        hit=support?null:{part,i:vertex,at:[0,1,2].map(k=>interpolate(rest,k))};
      }
    }
  }
  return hit;
}

function tearTools(parts,module,show){
  const MIN_LADDER_GAP_M=.032,MAX_SNAG_STAGE=5,MM_PER_STAGE=16;
  const FISHNET=3; // Material order in build.py and browser.rs.
  const count=$("damage"),canvas=document.querySelector("canvas");
  const hint=$("tip").textContent;
  let worker=null,epoch=0,enabled=false,failed=false,issued=0;
  let cracks=0;
  function status(){
    const total=issued+cracks;
    count.textContent=total===1?"1 tear":total+" tears";
    $("mend").disabled=total===0;
  }
  function fail(message){
    failed=true;
    $("tip").textContent="Tear tool unavailable · "+message;
    worker?.terminate();
    $("tear").disabled=$("snag").disabled=true;
    tool(false);
    console.error(message);
  }
  function prepare(){
    if(worker||failed)return;
    const url=URL.createObjectURL(new Blob(["("+damageWorker.toString()+")()"],{type:"text/javascript"}));
    try{worker=new Worker(url);}
    catch(e){fail(e.message);return;}
    finally{URL.revokeObjectURL(url);}
    worker.onerror=e=>fail(e.message);
    worker.onmessage=({data})=>{
      if(data.error){fail(data.error);return;}
      const p=parts[data.index];
      if(data.side){p.side=data.side;return;}
      if(data.epoch!==epoch||data.empty)return;
      p.cloth.patch(p.side,data);
      count.title="Last update "+data.ms.toFixed(1)+" ms in worker · "+(data.pixels.length/1024).toFixed(1)+" KiB";
      show();
    };
    for(const [index,p] of parts.entries()){
      const {rest,uv,intact:faces}=p.surface;
      worker.postMessage({module,index,mesh:{rest,uv,faces}});
    }
  }
  function clear(){
    epoch++;
    issued=0;
    for(const p of parts)p.cloth.clearDamage();
    if(!failed)worker?.postMessage({clear:true});
    status();show();
  }
  function tool(tear){
    if(tear)prepare();
    enabled=tear&&!failed;
    canvas.classList.toggle("tearing",enabled);
    $("tear").setAttribute("aria-pressed",enabled);
    $("grab").setAttribute("aria-pressed",!enabled);
    hintForView();
  }
  function begin(hit){
    if(!hit)return null;
    prepare();
    if(failed)return null;
    const event={index:parts.indexOf(hit.part),at:hit.at,seed:issued+3,stage:-1,epoch};
    issued++;status();
    return event;
  }
  // The cut itself lives in the mesh. Add a short ladder at its first
  // dropped stitch, independently of the size of the gap under tension.
  function broken(part,at,first){
    if(first){
      cracks++;status();part.runs=[];
    }
    if(part.runs.some(p=>Math.hypot(at[0]-p[0],at[1]-p[1],at[2]-p[2])<MIN_LADDER_GAP_M))return;
    part.runs.push(at);
    prepare();
    if(failed)return;
    worker.postMessage({index:parts.indexOf(part),epoch,mark:{at,seed:issued+cracks+2,hole:5,up:44,down:58,rungs:2.4}});
  }
  function repaired(){
    if(cracks){cracks=0;clear();}
  }
  // Manual snags use discrete visual stages.
  function grow(event,mm){
    if(!event||failed||event.epoch!==epoch)return;
    const target=Math.min(MAX_SNAG_STAGE,Math.floor(mm/MM_PER_STAGE));
    const fishnet=$("fabric").selectedIndex>=0&&bundle.fabrics[$("fabric").selectedIndex].knit===FISHNET;
    while(event.stage<target){
      const stage=++event.stage;
      const mark={at:event.at,seed:event.seed,hole:6+stage*5,up:21+stage*14,down:32+stage*21,rungs:fishnet?4:2.4};
      worker.postMessage({index:event.index,epoch,mark});
    }
  }
  function hintForView(){
    if(failed)return;
    const heat=$("heat").getAttribute("aria-pressed")==="true";
    $("tip").textContent=enabled?"Tap to snag · Drag farther to open a run":heat?"Area change · teal at rest, amber to red under stretch":hint;
  }
  $("tear").onclick=()=>tool(true);
  $("grab").onclick=()=>tool(false);

  status();
  return {clear,tool,begin,grow,broken,repaired,hintForView,get enabled(){return enabled;}};
}
