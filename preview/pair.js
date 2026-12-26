// Optional local lab. The two sides have independent solver state and share a single depth buffer.
// Keep face offsets in draw order. The renderer needs a list per UV vertex,
// while fracture needs a list per simulation input across all its UV islands.
function faceIndex(indices,count,binding){
  const first=new Uint32Array(count+1);
  const point=v=>binding?binding[v]:v;
  for(const v of indices){
    const a=point(v);
    if(a<count)first[a+1]++;
  }
  for(let i=1;i<=count;i++)first[i]+=first[i-1];
  const next=first.slice(),incident=new Uint32Array(first[count]);
  for(let i=0;i<indices.length;i++){
    const a=point(indices[i]);
    if(a<count)incident[next[a]++]=i-i%3;
  }
  return {first,incident};
}

function fittedRenderer(gl,canvas,scale,mode,orbit,program){
  const mapped=gl.getUniformLocation(program,"mapped");
  const torn=gl.getUniformLocation(program,"torn");
  gl.uniform1i(gl.getUniformLocation(program,"damageMap"),4);
  const samplers=["threadMap","coverageMap","reliefMap"];
  const textures=samplers.map((key,i)=>{
    gl.uniform1i(gl.getUniformLocation(program,key),i);
    return gl.createTexture();
  });
  // One bounded, filtered depth map for both stockings. Skip the extra
  // pass on the lighter preset and on the area diagnostic.
  const shadow=gl.createTexture(),fbo=gl.createFramebuffer();
  const shadowEnabled=gl.getUniformLocation(program,"shadowEnabled");
  const size=1024;
  if(bundle){
    gl.uniform1i(gl.getUniformLocation(program,"shadowMap"),3);
    gl.activeTexture(gl.TEXTURE3);
    gl.bindTexture(gl.TEXTURE_2D,shadow);
    gl.texStorage2D(gl.TEXTURE_2D,1,gl.DEPTH_COMPONENT24,size,size);
    gl.texParameteri(gl.TEXTURE_2D,gl.TEXTURE_MIN_FILTER,gl.NEAREST);
    gl.texParameteri(gl.TEXTURE_2D,gl.TEXTURE_MAG_FILTER,gl.NEAREST);
    gl.bindFramebuffer(gl.FRAMEBUFFER,fbo);
    gl.framebufferTexture2D(gl.FRAMEBUFFER,gl.DEPTH_ATTACHMENT,gl.TEXTURE_2D,shadow,0);
    gl.drawBuffers([gl.NONE]);
    gl.readBuffer(gl.NONE);
    gl.bindFramebuffer(gl.FRAMEBUFFER,null);
  }
  function shadows(parts){
    const top=Math.max(...parts.map(p=>p.limits[1])),bottom=Math.min(...parts.map(p=>p.limits[0]));
    gl.uniform2f(gl.getUniformLocation(program,"shadowFit"),(top+bottom)*.5,1.72/(top-bottom+.24));
    gl.activeTexture(gl.TEXTURE3);
    gl.bindTexture(gl.TEXTURE_2D,null);
    gl.bindFramebuffer(gl.FRAMEBUFFER,fbo);
    gl.viewport(0,0,size,size);
    gl.clear(gl.DEPTH_BUFFER_BIT);
    for(const p of parts)p.cloth.draw(4);
    gl.bindFramebuffer(gl.FRAMEBUFFER,null);
    gl.bindTexture(gl.TEXTURE_2D,shadow);
  }
  async function material(item){
    const images=await Promise.all(item.maps.map(async data=>{
      const img=new Image();
      img.src="data:image/png;base64,"+data;
      await img.decode();
      return img;
    }));
    // Replace the three maps together before resetting to the new knit.
    gl.pixelStorei(gl.UNPACK_COLORSPACE_CONVERSION_WEBGL,gl.NONE);
    images.forEach((img,i)=>{
      gl.activeTexture(gl.TEXTURE0+i);
      gl.bindTexture(gl.TEXTURE_2D,textures[i]);
      gl.texImage2D(gl.TEXTURE_2D,0,gl.RGBA,gl.RGBA,gl.UNSIGNED_BYTE,img);
      gl.texParameteri(gl.TEXTURE_2D,gl.TEXTURE_WRAP_T,gl.CLAMP_TO_EDGE);
      gl.generateMipmap(gl.TEXTURE_2D);
      gl.texParameteri(gl.TEXTURE_2D,gl.TEXTURE_MIN_FILTER,gl.LINEAR_MIPMAP_LINEAR);
    });
    gl.uniform1i(mapped,1);
  }
  function put(points,indices,coord){
    const vao=gl.createVertexArray();gl.bindVertexArray(vao);
    const vbo=gl.createBuffer();gl.bindBuffer(gl.ARRAY_BUFFER,vbo);
    const data=new Float32Array(points.length*3);
    const baseArea=new Float32Array(points.length/3);
    gl.bufferData(gl.ARRAY_BUFFER,data.byteLength,gl.DYNAMIC_DRAW);
    for(let i=0;i<3;i++){gl.enableVertexAttribArray(i);gl.vertexAttribPointer(i,3,gl.FLOAT,false,36,i*12);}
    gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER,gl.createBuffer());
    gl.bufferData(gl.ELEMENT_ARRAY_BUFFER,indices,gl.STATIC_DRAW);
    // A small pull changes the normals of its one-ring neighbors too.
    // Keep incident faces in draw order for the same rounded sums as a
    // full update. Face IDs stay stable when a split collapses triangles.
    const count=coord?points.length/3:0;
    const {first,incident}=coord?faceIndex(indices,count):{};
    const affected=new Uint8Array(count),changed=new Uint32Array(Math.floor(count/8));
    let full=true;
    function sparse(p){
      let n=0;
      for(let v=0,i=0;v<p.length;v+=3,i+=9){
        if(p[v]===data[i]&&p[v+1]===data[i+1]&&p[v+2]===data[i+2])continue;
        if(n===changed.length)return false;
        changed[n++]=v/3;
      }
      if(!n)return true;
      affected.fill(0);
      for(let i=0;i<n;i++){
        const v=changed[i];
        affected[v]=1;
        for(let j=first[v];j<first[v+1];j++){
          const k=incident[j];
          affected[indices[k]]=affected[indices[k+1]]=affected[indices[k+2]]=1;
        }
      }
      gl.bindBuffer(gl.ARRAY_BUFFER,vbo);
      // Merge nearby runs and bound driver calls even on scattered UVs.
      const gap=Math.ceil(count/12);
      let from=-1,last=-1;
      for(let v=0;v<count;v++){
        if(!affected[v])continue;
        if(from>=0&&v-last>gap){
          gl.bufferSubData(gl.ARRAY_BUFFER,36*from,data,9*from,9*(last-from+1));
          from=-1;
        }
        if(from<0)from=v;
        last=v;
        let sx=0,sy=0,sz=0,area=0;
        for(let j=first[v];j<first[v+1];j++){
          const k=incident[j],a=indices[k]*3,b=indices[k+1]*3,c=indices[k+2]*3;
          if(a===b)continue;
          const x=p[b]-p[a],y=p[b+1]-p[a+1],z=p[b+2]-p[a+2];
          const dx=p[c]-p[a],dy=p[c+1]-p[a+1],dz=p[c+2]-p[a+2];
          const nx=y*dz-z*dy,ny=z*dx-x*dz,nz=x*dy-y*dx;
          sx=Math.fround(sx+nx);sy=Math.fround(sy+ny);sz=Math.fround(sz+nz);
          area=Math.fround(area+Math.sqrt(nx*nx+ny*ny+nz*nz));
        }
        const d=1/(Math.sqrt(sx*sx+sy*sy+sz*sz)||1),i=9*v;
        data[i]=p[3*v];data[i+1]=p[3*v+1];data[i+2]=p[3*v+2];
        data[i+3]=sx*d;data[i+4]=sy*d;data[i+5]=sz*d;
        data[i+8]=area/(baseArea[v]||1);
      }
      gl.bufferSubData(gl.ARRAY_BUFFER,36*from,data,9*from,9*(last-from+1));
      return true;
    }
    // Area-weighted normals and the area change relative to the authored surface.
    function update(p,initial=false){
      if(!full&&coord&&sparse(p))return;
      full=false;
      for(let v=0,i=0;v<p.length;v+=3,i+=9){
        data[i]=p[v];data[i+1]=p[v+1];data[i+2]=p[v+2];
        data[i+3]=data[i+4]=data[i+5]=data[i+8]=0;
        if(initial&&coord){data[i+6]=coord[v/3*2];data[i+7]=coord[v/3*2+1];}
      }
      for(let i=0;i<indices.length;i+=3){
        const a=indices[i]*3,b=indices[i+1]*3,c=indices[i+2]*3;
        const x=p[b]-p[a],y=p[b+1]-p[a+1],z=p[b+2]-p[a+2];
        const u=p[c]-p[a],v=p[c+1]-p[a+1],w=p[c+2]-p[a+2];
        const nx=y*w-z*v,ny=z*u-x*w,nz=x*v-y*u;
        const area=Math.sqrt(nx*nx+ny*ny+nz*nz);
        for(let j=i;j<i+3;j++){
          const k=indices[j]*9;
          data[k+3]+=nx;data[k+4]+=ny;data[k+5]+=nz;data[k+8]+=area;
        }
      }
      for(let i=0,k=0;i<data.length;i+=9,k++){
        const d=1/(Math.sqrt(data[i+3]**2+data[i+4]**2+data[i+5]**2)||1);
        data[i+3]*=d;data[i+4]*=d;data[i+5]*=d;
        if(initial)baseArea[k]=data[i+8];
        data[i+8]=data[i+8]/(baseArea[k]||1);
      }
      gl.bindBuffer(gl.ARRAY_BUFFER,vbo);gl.bufferSubData(gl.ARRAY_BUFFER,0,data);
    }
    update(points,true);
    let damage=null,dirty=false;
    function clearDamage(){
      if(damage)gl.deleteTexture(damage);
      damage=null;
    }
    function patch(side,{x,y,w,h,pixels}){
      gl.activeTexture(gl.TEXTURE4);
      if(!damage){
        damage=gl.createTexture();
        gl.bindTexture(gl.TEXTURE_2D,damage);
        gl.texStorage2D(gl.TEXTURE_2D,1+Math.log2(side),gl.RGBA8,side,side);
        gl.texParameteri(gl.TEXTURE_2D,gl.TEXTURE_MIN_FILTER,gl.LINEAR_MIPMAP_LINEAR);
      }else gl.bindTexture(gl.TEXTURE_2D,damage);
      gl.texSubImage2D(gl.TEXTURE_2D,0,x,y,w,h,gl.RGBA,gl.UNSIGNED_BYTE,pixels);
      dirty=true;
    }
    // Short ends of yarn follow the two moving lips of the cut. Only
    // damaged cloth allocates a line buffer or submits an extra pass.
    let yarn=null,threadData=null,threads=0;
    function fringe(p,edges){
      if(!edges.length){threads=0;return;}
      if(!yarn){
        yarn=gl.createVertexArray();gl.bindVertexArray(yarn);
        threadData=gl.createBuffer();gl.bindBuffer(gl.ARRAY_BUFFER,threadData);
        gl.enableVertexAttribArray(0);gl.vertexAttribPointer(0,3,gl.FLOAT,false,24,0);
        gl.enableVertexAttribArray(2);gl.vertexAttribPointer(2,3,gl.FLOAT,false,24,12);
      }
      const needed=edges.length*12;
      if(!yarnData||yarnData.length<needed){
        yarnData=new Float32Array(needed*2);
        gl.bindBuffer(gl.ARRAY_BUFFER,threadData);
        gl.bufferData(gl.ARRAY_BUFFER,yarnData.byteLength,gl.DYNAMIC_DRAW);
      }
      threads=0;
      for(const [a,b] of edges){
        const x=p[b]-p[a],y=p[b+1]-p[a+1],z=p[b+2]-p[a+2];
        const length=Math.hypot(x,y,z);
        const seed=((a*137+b*179)%89)/89;
        const t=Math.min(.48,(.001+.004*seed)/Math.max(.0001,length));
        const i=threads*6;
        for(let k=0;k<3;k++){
          yarnData[i+k]=p[a+k];
          yarnData[i+6+k]=p[a+k]+(p[b+k]-p[a+k])*t;
        }
        yarnData[i+8]-=.001*seed;
        yarnData[i+3]=.55;yarnData[i+9]=.05;
        threads+=2;
      }
      gl.bindBuffer(gl.ARRAY_BUFFER,threadData);
      gl.bufferSubData(gl.ARRAY_BUFFER,0,yarnData,0,threads*6);
    }
    let yarnData=null;
    function ends(){
      if(!threads)return;
      gl.uniform1i(mode,5);gl.bindVertexArray(yarn);
      gl.drawArrays(gl.LINES,0,threads);
    }
    const intactArea=coord?baseArea.slice():null;
    function topology(changed){
      full=true;
      gl.bindVertexArray(vao);
      if(!changed){
        baseArea.set(intactArea);
        gl.bufferSubData(gl.ELEMENT_ARRAY_BUFFER,0,indices);
        return;
      }
      // Subtract the removed reference area too, or the area diagnostic
      // reports compression along every exposed edge.
      let from=indices.length,to=0;
      for(const [k,a,b,c] of changed){
        const x=points[3*b]-points[3*a],y=points[3*b+1]-points[3*a+1],z=points[3*b+2]-points[3*a+2];
        const u=points[3*c]-points[3*a],v=points[3*c+1]-points[3*a+1],w=points[3*c+2]-points[3*a+2];
        const area=Math.hypot(y*w-z*v,z*u-x*w,x*v-y*u);
        for(const i of [a,b,c])baseArea[i]=Math.max(0,baseArea[i]-area);
        from=Math.min(from,k);to=Math.max(to,k+3);
      }
      if(to>from)gl.bufferSubData(gl.ELEMENT_ARRAY_BUFFER,4*from,indices,from,to-from);
    }
    return {update,patch,topology,fringe,ends,clearDamage,draw(view){
      gl.uniform1i(torn,+!!damage);
      if(damage){
        gl.activeTexture(gl.TEXTURE4);
        gl.bindTexture(gl.TEXTURE_2D,damage);
        if(dirty){gl.generateMipmap(gl.TEXTURE_2D);dirty=false;}
      }
      gl.uniform1i(mode,view);gl.bindVertexArray(vao);
      gl.drawElements(gl.TRIANGLES,indices.length,gl.UNSIGNED_INT,0);
    }};
  }
  function frame(parts,heat,projection,view){
    gl.uniform3fv(orbit,view);
    const shade=!!bundle&&!heat&&$("fine").checked;
    if(shade)shadows(parts);
    gl.uniform1i(shadowEnabled,+shade);
    gl.viewport(0,0,canvas.width,canvas.height);gl.clear(gl.COLOR_BUFFER_BIT|gl.DEPTH_BUFFER_BIT);
    gl.uniform2fv(scale,projection);
    for(const p of parts)p.support.draw(-1);
    const layers=bundle&&!heat;
    gl.enable(gl.BLEND);
    gl.blendFuncSeparate(gl.SRC_ALPHA,gl.ONE_MINUS_SRC_ALPHA,gl.ONE,gl.ONE_MINUS_SRC_ALPHA);
    if(layers){
      // Accumulate yarn in front of the opaque supports without rejecting
      // folds hidden by other folds. Shade only the nearest layer below.
      gl.depthMask(false);
      for(const p of parts)p.cloth.draw(2);
      gl.depthMask(true);
    }
    gl.colorMask(false,false,false,false);
    for(const p of parts)p.cloth.draw(layers?3:+heat);
    gl.colorMask(true,true,true,true);
    gl.depthFunc(gl.EQUAL);
    for(const p of parts)p.cloth.draw(+heat);
    if(layers){
      gl.depthFunc(gl.LEQUAL);
      for(const p of parts)p.cloth.ends();
    }
    gl.disable(gl.BLEND);
    gl.depthFunc(gl.LESS);
  }
  return {put,frame,material};
}

function surface(bytes,count){
  const [nv,nt]=new Uint32Array(bytes.buffer,0,2);
  if(bytes.length!==8+nv*24+nt*12)throw Error("Invalid surface size");
  const rest=new Float32Array(bytes.buffer,8,nv*3);
  const uv=new Float32Array(bytes.buffer,8+nv*12,nv*2);
  const triangles=new Uint32Array(bytes.buffer,8+nv*20,nt*3);
  const binding=new Uint32Array(bytes.buffer,8+nv*20+nt*12,nv);
  if(binding.some(v=>v<0xfffffffe&&v>=count)||triangles.some(v=>v>=nv))throw Error("Invalid surface index");
  return {rest,uv,triangles,binding};
}

function specimen(bytes,sim,renderer,source){
  const [nv,nt,nr,sides]=new Uint32Array(bytes.buffer,0,4);
  const input=sim.reserve(bytes.length/4);
  if(!input)throw Error("Specimen exceeds the lab limit");
  new Uint8Array(sim.memory.buffer,input,bytes.length).set(bytes);
  const positions=new Float32Array(bytes.buffer,28,nv*3);
  const triangles=new Uint32Array(bytes.buffer,28+nv*12,nt*3);
  const rings=new Float32Array(bytes.buffer,28+12*(nv+nt));
  const ring=i=>i*(9+sides);
  // Offset the actual rest surface toward the fitted axis. The low-resolution
  // collision envelope can cross the rendered fabric at the knee.
  const rest=source?.rest??positions,faces=source?.triangles??triangles;
  const skin=rest.slice(),rendered=source?rest.slice():null;
  const limits=[Infinity,-Infinity],uv=source?.uv??new Float32Array(nv*2);
  const low=rings[ring(nr-1)+2],high=rings[2];
  for(let i=0;i<rest.length/3;i++){
    const z=rest[i*3+2],h=(high-z)/(high-low);
    limits[0]=Math.min(limits[0],z);limits[1]=Math.max(limits[1],z);
    const j=ring(Math.max(0,Math.min(nr-1,Math.round(h*(nr-1)))));
    for(let axis=0;axis<2;axis++){
      const k=i*3+axis;
      skin[k]+=(rings[j+axis]-skin[k])*.036;
    }
    if(!source){
      uv[2*i]=Math.atan2(positions[i*3+1]-rings[j+1],positions[i*3]-rings[j])/(2*Math.PI);
      uv[2*i+1]=h;
    }
  }
  // Reserve two indices for static trim and for the support above a cut.
  // Never pick or draw the invisible extension as part of the cuff.
  let visible=faces;
  if(source){
    const ix=[];
    for(let i=0;i<faces.length;i+=3){
      const a=faces[i],b=faces[i+1],c=faces[i+2];
      if(source.binding[a]===0xfffffffe||source.binding[b]===0xfffffffe||source.binding[c]===0xfffffffe)continue;
      ix.push(a,b,c);
    }
    visible=new Uint32Array(ix);
  }
  const intact=visible.slice();
  const {first:starts,incident}=faceIndex(visible,nv,source?.binding);
  const cloth=renderer.put(rest,visible,uv);
  const support=renderer.put(skin,faces);
  const p={cloth,support,sim,points:positions.slice(),limits,low,high,awake:false};
  if(source)p.surface={rest,uv,faces:visible,intact,posed:rendered,skin,binding:source.binding};
  const boundary=new Map(),loose=new Map(),changed=[];
  let rim=[],edges=[],smoothed=new Float32Array(0);
  function edgeKey(a,b){return Math.min(a,b)*bindingCount+Math.max(a,b);}
  const bindingCount=rest.length/3;
  function cutTriangle(k){
    if(visible[k]===visible[k+1])return;
    for(let i=0;i<3;i++){
      const a=visible[k+i],b=visible[k+(i+1)%3],key=edgeKey(a,b);
      if(boundary.delete(key))loose.set(key,[a,b]);
      else boundary.set(key,[a,b]);
    }
    changed.push([k,visible[k],visible[k+1],visible[k+2]]);
    visible[k+1]=visible[k+2]=visible[k];
  }
  function finishCut(repair=false){
    const links=new Map();
    function link(a,b){
      if(!links.has(a))links.set(a,[]);
      links.get(a).push(b);
    }
    for(const [a,b] of boundary.values()){link(a,b);link(b,a);}
    rim=[];edges=[];
    for(const [a,near] of links)if(near.length===2)rim.push([a*3,near[0]*3,near[1]*3]);
    for(const [a,b] of loose.values())if(links.has(a)&&links.has(b)){
      edges.push([a*3,b*3],[b*3,a*3]);
    }
    smoothed=new Float32Array(3*rim.length);
    cloth.topology(repair?null:changed);changed.length=0;
  }
  p.splits=0;
  p.repair=()=>{
    if(!p.splits)return;
    visible.set(intact);boundary.clear();loose.clear();
    finishCut(true);cloth.fringe(null,[]);p.splits=0;
  };
  p.fracture=()=>{
    const count=sim.split_count();
    if(count===p.splits)return null;
    let at;
    for(;p.splits<count;p.splits++){
      const i=p.splits;
      const bank=side=>new Uint32Array(sim.memory.buffer,sim.bank(i,side),sim.bank_len(i,side));
      const faces=new Set();
      for(const v of bank(0))for(let j=starts[v];j<starts[v+1];j++)faces.add(incident[j]);
      for(const v of bank(1))for(let j=starts[v];j<starts[v+1];j++){
        const k=incident[j];
        // Degenerate triangles preserve stable face IDs for picking and
        // remove every bridge shared by the two separated attachments.
        if(faces.has(k))cutTriangle(k);
      }
      at=Array.from(new Float32Array(sim.memory.buffer,sim.split_anchor(i),3));
    }
    finishCut();
    return at;
  };
  p.update=()=>{
    const ptr=sim.positions();
    p.points.set(new Float32Array(sim.memory.buffer,ptr,nv*3));
    if(source){
      for(let v=0;v<source.binding.length;v++){
        const i=source.binding[v];
        if(i>=0xfffffffe)continue;
        for(let k=0;k<3;k++)rendered[3*v+k]=rest[3*v+k]+(p.points[3*i+k]-positions[3*i+k]);
      }
    }
    if(rendered&&p.splits){
      // Round only the exposed render edges. Use a separate pass so the
      // result is independent of traversal order and never feeds the solve.
      for(let i=0;i<rim.length;i++){
        const [a,b,c]=rim[i];
        for(let j=0;j<3;j++)smoothed[i*3+j]=.46*rendered[a+j]+.27*(rendered[b+j]+rendered[c+j]);
      }
      for(let i=0;i<rim.length;i++)for(let j=0;j<3;j++)rendered[rim[i][0]+j]=smoothed[i*3+j];
      cloth.fringe(rendered,edges);
    }
    cloth.update(rendered??p.points);
  };
  return p;
}

async function start(){
  const canvas=document.querySelector("canvas"),pin=document.querySelector(".pin");
  pin.style.left=pin.style.top="50%";
  const paint=renderer(canvas,0,0,true);
  const decode=s=>Uint8Array.from(atob(s),c=>c.charCodeAt(0));
  const module=await WebAssembly.compile(decode(binary));
  const parts=fitted.map((data,i)=>{
    const bytes=decode(data);
    const source=bundle?surface(decode(bundle.surfaces[i]),new Uint32Array(bytes.buffer)[0]):null;
    return specimen(bytes,new WebAssembly.Instance(module).exports,paint,source);
  });
  const top=Math.max(...parts.map(p=>p.limits[1])),bottom=Math.min(...parts.map(p=>p.limits[0]));
  const length=top-bottom,view=[0,0,-.5*(top+bottom)];
  let profile=0,scale=1,zoom=1,heat=false,held=null,pointer=null,demo=null,previous=0;
  const projection=new Float32Array(2);
  function show(){repaint=false;paint.frame(parts,heat,projection,view);}
  let repaint=false;
  const tears=bundle?tearTools(parts,module,()=>{repaint=true;}):null;
  function resize(){
    const dpr=Math.min(devicePixelRatio,2),w=canvas.clientWidth,h=canvas.clientHeight;
    canvas.width=w*dpr;canvas.height=h*dpr;
    scale=zoom*Math.min(w/.57,h/(length*1.28));
    projection[0]=2*scale/w;projection[1]=2*scale/h;
    document.querySelector(".scale i").style.width=scale*.05+"px";
    show();
  }
  function reset(refit=true){
    demo=held=pointer=null;pin.style.display="none";
    for(const p of parts){
      if(!refit)p.sim.again();
      else if(!p.sim.dress(+$("fine").checked,+$("friction").value,profile))throw Error("Unable to fit stocking");
      if(refit&&tears&&$("rip").checked&&!p.sim.breakable())throw Error("Unable to enable knit fracture");
      p.repair();p.awake=false;p.update();
    }
    if(tears)tears.repaired();
    $("slip").textContent="0 mm";$("active").textContent="0";$("ms").textContent="—";$("state").textContent="Ready";
    show();
  }
  function locate(x,z,only){
    let best=null;
    const tolerance=Math.max(.009,12/scale)**2;
    const c=Math.cos(view[0]),s=Math.sin(view[0]);
    for(const part of only?[only]:parts){
      const p=part.points;
      for(let i=0;i<p.length;i+=3){
        const u=p[i]*c-p[i+1]*s,depth=p[i]*s+p[i+1]*c;
        const d=(u-x)**2+(p[i+2]-z)**2;
        if(!only&&d>tolerance)continue;
        // Prefer visible vertices when opposite sides overlap in projection.
        const score=d-(only?0:depth*.00065);
        if(!best||score<best.score)best={part,i:i/3,score};
      }
    }
    return best;
  }
  function marker(){
    if(!held)return;
    const p=held.part.points,k=held.i*3;
    const x=scale*(view[1]+p[k]*Math.cos(view[0])-p[k+1]*Math.sin(view[0]));
    const y=-scale*(view[2]+p[k+2]);
    pin.style.display="block";
    pin.style.transform="translate(-50%,-50%) translate("+x+"px,"+y+"px)";
  }
  function grab(hit,roll=false,force=+$("force").value){
    if(!hit)return;
    const take=roll?hit.part.sim.grab:hit.part.sim.pinch_local;
    if(!take(hit.i,force/10))return;
    $("slip").textContent="0 mm";
    held={...hit,prior:hit.part.splits};hit.part.awake=true;marker();$("state").textContent="Pinched";
  }
  function release(){
    if(held){held.part.sim.release();held.part.awake=true;}
    held=pointer=demo=null;pin.style.display="none";
  }
  canvas.oncontextmenu=e=>e.preventDefault();
  canvas.onpointerdown=e=>{
    if(pointer)return;
    if(demo)release();
    let mark=null;
    if(e.button===0&&!e.shiftKey){
      const x=(e.offsetX-canvas.clientWidth/2)/scale-view[1],z=(canvas.clientHeight/2-e.offsetY)/scale-view[2];
      if(tears?.enabled){
        const hit=tearHit(parts,x,z,view[0]);
        if(!hit)return;
        mark=tears.begin(hit);
        tears.grow(mark,0);
      }else{
        // Near a hole the closest projected point can be on the other
        // bank or on the back of the leg. Use the actual surviving face.
        const hit=parts.some(p=>p.splits)?tearHit(parts,x,z,view[0]):locate(x,z);
        grab(hit);
        if(!held)return;
      }
    }
    pointer={id:e.pointerId,mark,x0:e.clientX,y0:e.clientY,x:e.clientX,y:e.clientY,pan:e.shiftKey};
    canvas.setPointerCapture(e.pointerId);
  };
  canvas.onpointermove=e=>{
    if(pointer?.id!==e.pointerId)return;
    const dx=e.clientX-pointer.x,dy=e.clientY-pointer.y;
    if(pointer.mark){
      tears.grow(pointer.mark,1000*Math.hypot(e.clientX-pointer.x0,e.clientY-pointer.y0)/scale);
      if(!held)return;
    }
    if(held){
      held.part.sim.drag(dx*Math.cos(view[0])/scale,-dx*Math.sin(view[0])/scale,-dy/scale);
      held.part.awake=true;
    }else{
      if(pointer.pan){view[1]+=dx/scale;view[2]-=dy/scale;}else view[0]+=dx*.008;
      show();
    }
    pointer.x=e.clientX;pointer.y=e.clientY;
  };
  canvas.onwheel=e=>{
    e.preventDefault();
    const before=scale;
    zoom=Math.max(1,Math.min(3.5,zoom*Math.exp(-e.deltaY*.001)));
    resize();
    view[1]+=(e.offsetX-canvas.clientWidth/2)*(1/scale-1/before);
    view[2]+=(canvas.clientHeight/2-e.offsetY)*(1/scale-1/before);
    if(zoom===1){view[1]=0;view[2]=-.5*(top+bottom);}
    show();marker();
  };
  canvas.onpointerup=e=>{
    if(pointer?.id!==e.pointerId)return;
    if(pointer.mark)tears.grow(pointer.mark,1000*Math.hypot(e.clientX-pointer.x0,e.clientY-pointer.y0)/scale);
    release();
  };
  canvas.onlostpointercapture=canvas.onpointercancel=e=>{if(pointer?.id===e.pointerId)release();};
  window.onblur=release;
  function home(){zoom=1;view.splice(0,3,0,0,-.5*(top+bottom));resize();reset(false);}
  function sample(edge,roll=false){
    home();
    const p=parts[0],sign=Math.sign(p.points[0]||1);
    grab(locate(sign*(edge ? .087 : .19),edge?p.high:(p.high*.73+p.low*.27),p),roll);
    if(held)demo={edge,sign,roll,frame:0};
  }
  controls(sample,home,reset,value=>{heat=value;tears?.hintForView();show();});
  if(tears){
    $("rip").onchange=()=>reset();
    $("reset").onclick=()=>{tears.clear();tears.tool(false);home();};
    $("mend").onclick=()=>{
      tears.clear();
      if(parts.some(p=>p.splits))reset(false);
    };
    $("hard").onclick=()=>{
      tears.clear();tears.tool(false);home();
      const p=parts[0],sign=Math.sign(p.points[0]||1),z=p.high*.60+p.low*.40;
      const x=sign*.085;
      zoom=2.15;
      view.splice(0,3,0,-x-sign*.035,-z);
      resize();
      grab(locate(x,z),false,25);
      if(held)demo={hard:true,sign,frame:0};
    };
    $("snag").onclick=()=>{
      home();
      const p=parts[0],z=p.high*.57+p.low*.43;
      const x=(p.points[0]<0?-1:1)*.085;
      const hit=tearHit(parts,x,z,0);
      if(!hit)return;
      zoom=2.65;
      view.splice(0,3,0,-x,-z+.025);
      resize();
      tears.grow(tears.begin(hit),80);
      tears.tool(true);
    };
  }
  $("roll").onclick=()=>sample(true,true);
  $("focus").onclick=()=>{
    if(zoom>1){zoom=1;view[1]=0;view[2]=-.5*(top+bottom);}
    else{zoom=2.3;view[1]=0;view[2]=-(top-.18);}
    resize();marker();
  };
  function tick(time){
    requestAnimationFrame(tick);
    if(!demo&&!parts.some(p=>p.awake)){if(repaint)show();return;}
    const elapsed=time-previous;
    if(elapsed<1000/60-.6)return;
    previous=elapsed>33?time:previous+1000/60;
    if(demo){
      const f=demo.frame++;
      if(f<45){
        const local=demo.edge&&!demo.roll;
        const x=demo.hard ? .00165 : local ? .00048 : demo.edge ? 0 : .0014;
        held.part.sim.drag(demo.sign*x,local&&f<12 ? .00065:0,demo.edge?(local?-.00175:-.0027):0);
      }
      if(f===82)release();
    }
    let moving=0,duration=0;
    for(const p of parts){
      if(!p.awake&&p!==held?.part)continue;
      const start=performance.now(),count=p.sim.step();
      duration+=performance.now()-start;moving+=count;
      if(tears){
        const at=p.fracture();
        if(at)tears.broken(p,at,p.splits===held?.prior+1);
      }
      p.awake=count>0;p.update();
    }
    show();marker();
    if(held)$("slip").textContent=Math.round(held.part.sim.slip()*1000)+" mm";
    $("ms").textContent=duration.toFixed(2)+" ms";
    $("active").textContent=moving.toLocaleString();
    $("state").textContent=held?(held.part.splits>held.prior?"Torn · held":"Pinched"):moving?"Settling":"At rest";
  }
  if(bundle){
    const select=$("fabric");
    $("turn").onclick=()=>{view[0]+=Math.PI;show();marker();};
    for(const entry of bundle.fabrics)select.add(new Option(entry.name));
    async function swap(){
      select.disabled=true;
      try{
        const style=bundle.fabrics[select.selectedIndex];
        await paint.material(style);
        profile=style.knit;
        tears.clear();
      }finally{select.disabled=false;}
    }
    select.onchange=()=>swap().then(reset).catch(e=>{$("tip").textContent=e.message;});
    await swap();
  }
  resize();reset();new ResizeObserver(resize).observe(canvas);requestAnimationFrame(tick);
}
if(typeof document!=="undefined")start().catch(e=>{$("state").textContent="Unavailable";$("tip").textContent=e.message;console.error(e)});
