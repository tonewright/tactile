const {chromium}=require("playwright-core");
const {pathToFileURL}=require('node:url');
(async()=>{
 const b=await chromium.launch({channel:'chrome',headless:true});
 try {
 const p=await b.newPage({viewport:{width:1250,height:940}});
 p.on('pageerror',err=>console.error(err.message));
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
 for(const fine of [false,true]){
   await p.locator('#fine').setChecked(fine);
   const actions=process.argv[4]?.split(',')??(await p.locator('#hard').count()?['edge','patch','roll','intact','hard']:['edge','patch','roll']);
   for(const action of actions){
     if(action==='intact'||action==='hard')await p.locator('#rip').setChecked(action==='hard');
     const all=[],rates=[];
     for(let rep=0;rep<3;rep++){
      await p.evaluate(id=>{window.rows=[];window.queries=[];document.querySelector('#'+id).click();window.run=1},action==='intact'?'hard':action);
      await p.waitForFunction(()=>window.run===0);
      if(action==='intact'||action==='hard'){
        const count=await p.locator('#damage').textContent();
        if((count==='0 tears')!==(action==='intact'))throw Error(action+' produced '+count);
      }
      const measured=await p.evaluate(()=>{
        const valid=gpu&&!g.getParameter(gpu.GPU_DISJOINT_EXT);
        for(const [f,q] of queries){
          if(valid&&rows[f-1]&&g.getQueryParameter(q,g.QUERY_RESULT_AVAILABLE))rows[f-1].gpu=g.getQueryParameter(q,g.QUERY_RESULT)/1e6;
          g.deleteQuery(q);
        }
        return rows.filter(r=>r.ticks>2&&r.ticks<=90);
      });
      if(measured.length<2)throw Error("Insufficient worker samples");
      if(rep){
        all.push(...measured);
        const first=measured[0],last=measured.at(-1),seconds=(last.t-first.t)/1000;
        rates.push([Math.round((last.ticks-first.ticks)/seconds),Math.round((measured.length-1)/seconds),last.skipped]);
      }
     }
     const stats=k=>{const a=all.map(v=>v[k]).filter(Number.isFinite).sort((a,b)=>a-b);return [.5,.95].map(f=>a[Math.ceil(f*a.length)-1]?.toFixed(2)??'n/a').join('/')};
     console.log(fine?'fine':'light',action,'n',all.length,'median/p95 ms',...['solve','map','cpu','gpu','age','interval'].map(k=>k+' '+stats(k)), 'buffers KiB '+stats('bytes'),'tickHz/drawHz/dropped',rates.map(a=>a.join('/')).join(' '));
   }
 }
 } finally {await b.close()}
})()
