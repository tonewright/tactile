const {chromium}=require("playwright-core");
const {pathToFileURL}=require('node:url');
(async()=>{
 const b=await chromium.launch({channel:'chrome',headless:true});
 try {
 const p=await b.newPage({viewport:{width:1250,height:940}});
 let error;
 p.on('pageerror',err=>{error=err;console.error(err.message);});
 p.on("console",m=>{if(m.type()==="error")console.error(m.text().slice(0,100))});
 // Time the final packaged code on one browser and adapter. Delay reading GPU queries.
 const file=process.argv[2]??'target/Tactile-local.html';
 await p.addInitScript(()=>{
   window.rows=[];
   window.run=0;
   window.tactileSample=sample=>{window.sample=sample};
   const raf=window.requestAnimationFrame.bind(window);
   let last=0;
   window.requestAnimationFrame=cb=>raf(t=>{
     const mark=performance.now();
     window.painted=false;window.bytes=0;window.sample=null;cb(t);
     if(cb.name==='tick'&&window.painted){
       if(window.run>0){
         const frame=window.run++;
         if(!window.sample||window.sample.ticks<=100){
           if(frame>220)throw Error("No worker progress");
           rows.push({frame,...window.sample,bytes:window.bytes/1024,cpu:performance.now()-mark,interval:t-last,t});
         }
         else window.run=0;
       }
       last=t;
     }
   });
   const ctx=HTMLCanvasElement.prototype.getContext;
   HTMLCanvasElement.prototype.getContext=function(...a){
     const ret=ctx.apply(this,a);
     if(a[0]==='webgl2'){
       window.g=ret;
       window.gpu=ret.getExtension("EXT_disjoint_timer_query_webgl2");
       window.queries=[];
     }
     return ret;
   };
 });
 await p.goto(pathToFileURL(file).href);
 await p.waitForFunction(()=>document.querySelector("#state").textContent==="Ready");
 if(!await p.locator('#roll').count())throw Error("Supply a fitted pair");
 if(process.argv[3]){
   await p.selectOption('#fabric',{index:Number(process.argv[3])});
   await p.waitForFunction(()=>!document.querySelector("#fabric").disabled);
 }
 console.log(b.version(),await p.evaluate(()=>{const info=g.getExtension('WEBGL_debug_renderer_info');return info?g.getParameter(info.UNMASKED_RENDERER_WEBGL):'Unknown GPU'}));
 await p.evaluate(()=>{
   const upload=g.bufferSubData.bind(g);
   g.bufferSubData=(target,offset,data,...range)=>{
     window.bytes+=range[1]?range[1]*data.BYTES_PER_ELEMENT:data.byteLength;
     return upload(target,offset,data,...range);
   };
   const clear=g.clear.bind(g),disable=g.disable.bind(g);
   let q=null;
   g.clear=bits=>{window.painted=true;
     if(gpu&&window.run>0&&!q){
       q=g.createQuery();g.beginQuery(gpu.TIME_ELAPSED_EXT,q);
     }
     return clear(bits);
   };
   g.disable=x=>{
     const ret=disable(x);
     if(q&&x===g.BLEND){g.endQuery(gpu.TIME_ELAPSED_EXT);queries.push([window.run,q]);q=null;}
     return ret;
   };
 });
 // Optional independent draw stream. Measure actual service time and
 // cadence so an overloaded browser cannot silently reduce the workload.
 const load=Number(process.argv.find(arg=>arg.startsWith("--load="))?.slice(7)??0);
 if(load)await p.evaluate(draws=>{
   if(!Number.isInteger(draws)||draws<1||draws>64)throw Error("Expected 1 to 64 draws");
   const gl=new OffscreenCanvas(1920,1080).getContext("webgl2",{antialias:false,depth:false});
   const ext=gl.getExtension("EXT_disjoint_timer_query_webgl2");
   if(!ext)throw Error("Missing WebGL timing support");
   const program=gl.createProgram();
   for(const [type,body] of [
     [gl.VERTEX_SHADER,"void main(){gl_Position=vec4(gl_VertexID==1?3.:-1.,gl_VertexID==2?3.:-1.,0.,1.);}"],
     [gl.FRAGMENT_SHADER,`precision highp float;
       out vec4 pixel;
       void main(){
         vec4 v=gl_FragCoord.xyxy*.0001;
         for(int i=0;i<64;i++)v=fract(v.wxyz*1.17+v.zxyw*v);
         pixel=v;
       }`]
   ]){
     const shader=gl.createShader(type);
     gl.shaderSource(shader,"#version 300 es\n"+body);
     gl.compileShader(shader);
     gl.attachShader(program,shader);
   }
   gl.linkProgram(program);
   if(!gl.getProgramParameter(program,gl.LINK_STATUS))throw Error(gl.getProgramInfoLog(program));
   gl.useProgram(program);
   gl.enable(gl.BLEND);
   gl.blendFunc(gl.SRC_ALPHA,gl.ONE_MINUS_SRC_ALPHA);
   const queue=[];
   window.loadTimes=[];
   let next=0;
   function frame(t){
     requestAnimationFrame(frame);
     if(t<next)return;
     next=Math.max(next+1000/120,t);
     if(gl.getParameter(ext.GPU_DISJOINT_EXT))throw Error("Invalid load timing");
     while(queue.length&&gl.getQueryParameter(queue[0].q,gl.QUERY_RESULT_AVAILABLE)){
       const {q,start}=queue.shift();
       loadTimes.push({start,time:gl.getQueryParameter(q,gl.QUERY_RESULT)/1e6});
       gl.deleteQuery(q);
     }
     if(queue.length>=3)return;
     const q=gl.createQuery();
     gl.beginQuery(ext.TIME_ELAPSED_EXT,q);
     for(let i=0;i<draws;i++)gl.drawArrays(gl.TRIANGLES,0,3);
     gl.endQuery(ext.TIME_ELAPSED_EXT);gl.flush();
     queue.push({q,start:t});
   }
   requestAnimationFrame(frame);
 },load);
 const compute=process.argv.includes('--gpu'),both=process.argv.includes('--both');
 await p.locator('#both').setChecked(both);
 await p.locator('#compute').setChecked(compute);
 if(compute){
   await p.waitForFunction(()=>document.querySelector("#backend").textContent!=="CPU");
   if(await p.locator("#backend").textContent()!=="WebGPU")throw Error(await p.locator("#backend").getAttribute("title"));
 }
 console.log(compute?"WebGPU":"CPU",both?"pair":"single");
 for(const fine of process.argv.includes('--fine')?[true]:[false,true]){
   await p.locator('#fine').setChecked(fine);
   const actions=process.argv[4]?.split(',')??(await p.locator('#hard').count()?['edge','patch','roll','intact','hard']:['edge','patch','roll']);
   for(const action of actions){
     if(action==='intact'||action==='hard')await p.locator('#rip').setChecked(action==='hard');
     const all=[],rates=[],service=[];
     for(let rep=0;rep<3;rep++){
      await p.evaluate(id=>{window.rows=[];window.queries=[];document.querySelector('#'+id).click();window.run=1},action==='intact'?'hard':action);
      await p.waitForFunction(()=>window.run===0);
      if(action==='intact'||action==='hard'){
        const count=await p.locator('#damage').textContent();
        if(count!==(action==='intact'?'0 tears':both?'2 tears':'1 tear'))throw Error(action+' produced '+count);
      }
      const measured=await p.evaluate(()=>{
        const valid=gpu&&!g.getParameter(gpu.GPU_DISJOINT_EXT);
        for(const [f,q] of queries){
          if(valid&&rows[f-1]&&g.getQueryParameter(q,g.QUERY_RESULT_AVAILABLE))rows[f-1].gpu=g.getQueryParameter(q,g.QUERY_RESULT)/1e6;
          g.deleteQuery(q);
        }
        return rows.filter(r=>r.ticks>2&&r.ticks<=90);
      });
      if(error)throw error;
      if(measured.length<2)throw Error("Insufficient worker samples");
      if(compute&&measured.some(r=>r.pieces!==(both?2:1)))throw Error("Missing GPU solves: "+JSON.stringify(measured.find(r=>r.pieces!==(both?2:1)))+" "+await p.locator("#backend").getAttribute("title"));
      if(rep){
        all.push(...measured);
        if(load){
          const times=await p.evaluate(([a,b])=>loadTimes.filter(r=>r.start>=a&&r.start<=b),[measured[0].t,measured.at(-1).t]);
          if(times.length<10)throw Error("Insufficient background draws");
          service.push(...times.map(r=>r.time));
          console.log("competing Hz",Math.round((times.length-1)*1000/(times.at(-1).start-times[0].start)));
        }
        const first=measured[0],last=measured.at(-1),seconds=(last.t-first.t)/1000;
        rates.push([Math.round(1000*(last.ticks-first.ticks)/(last.completed-first.completed)),Math.round((measured.length-1)/seconds),last.skipped]);
      }
     }
     if(load){
       service.sort((a,b)=>a-b);
       console.log("competing GPU median/p95 ms",...[.5,.95].map(f=>service[Math.ceil(f*service.length)-1].toFixed(2)));
     }
     const stats=k=>{const a=all.map(v=>v[k]).filter(Number.isFinite).sort((a,b)=>a-b);return [.5,.95].map(f=>a[Math.ceil(f*a.length)-1]?.toFixed(2)??'n/a').join('/')};
     console.log(fine?'fine':'light',action,'n',all.length,'median/p95 ms',...['solve',...compute?['prepare','encode','wait','kernel','post','upload','dispatches']:[],'map','cpu','gpu','age','interval'].map(k=>k+' '+stats(k)), 'buffers KiB '+stats('bytes'),'tickHz/drawHz/dropped',rates.map(a=>a.join('/')).join(' '));
   }
 }
 } finally {await b.close()}
})()
