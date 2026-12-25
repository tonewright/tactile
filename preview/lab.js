async function start(){
  const {instance:{exports:sim}}=await WebAssembly.instantiate(Uint8Array.from(atob(binary),c=>c.charCodeAt(0)));
  const canvas=document.querySelector("canvas"),pin=document.querySelector(".pin");
  const n=sim.around(),rows=sim.rows(),draw=renderer(canvas,n,rows);
  const points=new Float32Array(n*rows*3);
  let scale=1,heat=false,awake=false,held=false,last,previous=0,demo=null,pointer=null;
  function show(){draw(points,heat,scale)}
  function refresh(){
    const at=sim.positions();
    points.set(new Float32Array(sim.memory.buffer,at,points.length));
    show();
  }
  function resize(){
    const dpr=Math.min(devicePixelRatio,2);
    canvas.width=canvas.clientWidth*dpr;canvas.height=canvas.clientHeight*dpr;
    scale=Math.min(canvas.clientWidth/.235,canvas.clientHeight/.353);
    document.querySelector(".scale i").style.width=scale*.05+"px";
    show();
  }
  function reset(){
    demo=null;held=false;pointer=null;pin.style.display="none";awake=false;
    sim.reset(+$("fine").checked,+$("friction").value);
    $("active").textContent="0";$("ms").textContent="—";$("state").textContent="Ready";
    refresh();
  }
  function marker(i){
    pin.style.display="block";pin.style.left=(canvas.clientWidth/2+points[3*i]*scale)+"px";
    pin.style.top=(canvas.clientHeight/2-(points[3*i+2]+.12)*scale)+"px";
  }
  function grab(i){
    if(!sim.grab(i,+$("force").value/10))return false;
    last=i;held=awake=true;marker(i);$("state").textContent="Pinched";return true;
  }
  function release(){
    if(held){sim.release();awake=true;}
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
    if(i<0||!grab(i))return;
    pointer={id:e.pointerId,x:e.clientX,y:e.clientY};
    canvas.setPointerCapture(e.pointerId);
  };
  canvas.onpointermove=e=>{
    if(pointer?.id!==e.pointerId)return;
    const dx=(e.clientX-pointer.x)/scale,dz=(pointer.y-e.clientY)/scale;
    // A front-facing pull also lifts off the support. A silhouette pull stays in the image plane.
    const facing=Math.max(0,points[last*3+1]/.05);
    sim.drag(dx,Math.min(1,facing)*Math.abs(dx)*.45,dz);
    pointer.x=e.clientX;pointer.y=e.clientY;awake=true;
  };
  canvas.onlostpointercapture=canvas.onpointerup=canvas.onpointercancel=e=>{
    if(pointer?.id===e.pointerId)release();
  };
  window.onblur=release;
  function sample(edge){
    reset();
    if(grab(edge?n/4:n*((rows-1)/2)+1))demo={edge,frame:0};
  }
  controls(sample,reset,reset,value=>{heat=value;show();});
  function tick(time){
    requestAnimationFrame(tick);
    if(!awake&&!demo)return;
    const elapsed=time-previous;
    if(elapsed<1000/60-.6)return;
    previous=elapsed>33?time:previous+1000/60;
    if(demo){
      const f=demo.frame++;
      if(f<45)sim.drag(demo.edge?0:.00115,0,demo.edge?-.00175:0);
      if(f===82)release();
    }
    const start=performance.now(),moving=sim.step(),duration=performance.now()-start;
    refresh();
    if(held)marker(last);
    $("ms").textContent=duration.toFixed(2)+" ms";
    $("active").textContent=moving.toLocaleString();
    $("state").textContent=held?"Pinched":moving?"Settling":"At rest";
    awake=moving>0;
  }
  resize();reset();new ResizeObserver(resize).observe(canvas);requestAnimationFrame(tick);
}
start().catch(e=>{$("state").textContent="Unavailable";$("tip").textContent=e.message;console.error(e)});
