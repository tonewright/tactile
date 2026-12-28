async function start(){
  const module=await WebAssembly.compile(Uint8Array.from(atob(binary),c=>c.charCodeAt(0)));
  const canvas=document.querySelector("canvas"),pin=document.querySelector(".pin");
  // Query the static grid dimensions. Only the worker creates a garment.
  const sim=new WebAssembly.Instance(module).exports;
  const n=sim.around(),rows=sim.rows(),draw=renderer(canvas,n,rows);
  const points=new Float32Array(n*rows*3);
  let scale=1,heat=false,held=false,last,demo=null,pointer=null;
  let profile=null;
  function show(){draw(points,heat,scale,profile)}
  const physics=motion(module,[null],tick,pose=>{
    points.set(pose.points);
    if(pose.skin){
      if(profile?.length!==pose.skin.length)profile=new Float32Array(pose.skin.length);
      profile.set(pose.skin);
    }else profile=null;
  });
  function resize(){
    const dpr=Math.min(devicePixelRatio,2);
    canvas.width=canvas.clientWidth*dpr;canvas.height=canvas.clientHeight*dpr;
    scale=Math.min(canvas.clientWidth/.235,canvas.clientHeight/.353);
    document.querySelector(".scale i").style.width=scale*.05+"px";
    show();
  }
  function reset(){
    demo=null;held=false;pointer=null;pin.style.display="none";
    physics.reset(true);
    $("active").textContent="0";$("ms").textContent="—";$("state").textContent="Fitting";
  }
  function marker(i){
    pin.style.display="block";pin.style.left=(canvas.clientWidth/2+points[3*i]*scale)+"px";
    pin.style.top=(canvas.clientHeight/2-(points[3*i+2]+.12)*scale)+"px";
  }
  function grab(i,by=null,roll=false){
    physics.grab(0,i,+$("force").value/PINCH_N,false,by,null,roll);
    last=i;held=true;marker(i);$("state").textContent="Pinched";return true;
  }
  function release(){
    if(held)physics.release();
    held=false;pointer=null;pin.style.display="none";demo=null;
  }
  function pick(e){
    const r=canvas.getBoundingClientRect(),x=(e.clientX-r.left-r.width/2)/scale,z=-(e.clientY-r.top-r.height/2)/scale-.12;
    let best=-1,score=0.009**2;
    for(let i=0;i<points.length;i+=3){
      if(points[i+1]<-.003)continue;
      const d=(points[i]-x)**2+(points[i+2]-z)**2;
      if(d<score){score=d;best=i/3;}
    }
    return best;
  }
  canvas.onpointerdown=e=>{
    if(pointer!==null||e.button!==0)return;
    if(demo)release();
    const i=pick(e);
    if(i<0||!grab(i,null,e.altKey))return;
    pointer={id:e.pointerId,x:e.clientX,y:e.clientY};
    canvas.setPointerCapture(e.pointerId);
  };
  canvas.onpointermove=e=>{
    if(pointer?.id!==e.pointerId)return;
    const dx=(e.clientX-pointer.x)/scale,dz=(pointer.y-e.clientY)/scale;
    // A front-facing pull also lifts off the support. A silhouette pull stays in the image plane.
    const facing=Math.max(0,points[last*3+1]/.05);
    physics.drag(dx,Math.min(1,facing)*Math.abs(dx)*.45,dz);
    pointer.x=e.clientX;pointer.y=e.clientY;
  };
  canvas.onlostpointercapture=canvas.onpointerup=canvas.onpointercancel=e=>{
    if(pointer?.id===e.pointerId)release();
  };
  window.onblur=release;
  function sample(edge){
    reset();
    demo=grab(edge?n/4:n*((rows-1)/2)+1,edge?[0,0,-.000875]:[.000575,0,0],edge);
  }
  controls(sample,reset,reset,value=>{heat=value;show();});
  function tick(){
    const frame=physics.poll();
    if(!frame)return;
    if(frame.current&&!frame.held&&held){
      held=false;pointer=demo=null;pin.style.display="none";
    }
    show();
    if(held)marker(last);
    $("state").textContent=held?"Pinched":!frame.ticks?"Ready":frame.active?"Settling":"At rest";
  }
  resize();reset();new ResizeObserver(resize).observe(canvas);
}
start().catch(e=>{$("state").textContent="Unavailable";$("tip").textContent=e.message;console.error(e)});
