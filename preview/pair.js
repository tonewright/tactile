// Optional local lab. The two sides have independent solver state and share a single depth buffer.
function fittedRenderer(gl,canvas,scale,mode,orbit,program,compress){
  const mapped=gl.getUniformLocation(program,"mapped");
  const torn=gl.getUniformLocation(program,"torn");
  gl.uniform1i(gl.getUniformLocation(program,"damageMap"),4);
  const samplers=bundle?.packed?["threadMap","coverageMap"]:["threadMap","coverageMap","reliefMap"];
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
    for(const p of parts)p.cloth.draw(PASS_SHADOW);
    gl.bindFramebuffer(gl.FRAMEBUFFER,null);
    gl.bindTexture(gl.TEXTURE_2D,shadow);
  }
  async function material(item){
    const images=await Promise.all(item.maps.map(async data=>{
      if(bundle.packed){
        const blob=bundle.external?await fetch(data).then(r=>{
          if(!r.ok)throw Error("Material is unavailable");
          return r.blob();
        }):new Blob([Uint8Array.fromBase64?Uint8Array.fromBase64(data):Uint8Array.from(atob(data),c=>c.charCodeAt(0))],{type:"image/webp"});
        return createImageBitmap(blob,{premultiplyAlpha:"none",colorSpaceConversion:"none"});
      }
      const img=new Image();
      img.src="data:image/png;base64,"+data;
      await img.decode();
      return img;
    }));
    // Replace all maps together before resetting to the new knit.
    gl.pixelStorei(gl.UNPACK_COLORSPACE_CONVERSION_WEBGL,gl.NONE);
    images.forEach((img,i)=>{
      gl.activeTexture(gl.TEXTURE0+i);
      gl.bindTexture(gl.TEXTURE_2D,textures[i]);
      gl.texImage2D(gl.TEXTURE_2D,0,gl.RGBA,gl.RGBA,gl.UNSIGNED_BYTE,img);
      img.close?.();
      gl.texParameteri(gl.TEXTURE_2D,gl.TEXTURE_WRAP_T,gl.CLAMP_TO_EDGE);
      gl.generateMipmap(gl.TEXTURE_2D);
      gl.texParameteri(gl.TEXTURE_2D,gl.TEXTURE_MIN_FILTER,gl.LINEAR_MIPMAP_LINEAR);
    });
    gl.uniform1i(mapped,1);
  }
  function put(points,indices,coord,outer){
    const vao=gl.createVertexArray();gl.bindVertexArray(vao);
    const vbo=gl.createBuffer();gl.bindBuffer(gl.ARRAY_BUFFER,vbo);
    const {data}=vertexStream(points,indices,coord);
    if(outer){
      // Orient the support toward the original surface even on reversed islands.
      for(let i=0,v=0;i<data.length;i+=9,v+=3){
        if(data[i+3]*(outer[v]-points[v])+data[i+4]*(outer[v+1]-points[v+1])+data[i+5]*(outer[v+2]-points[v+2])<0){
          data[i+3]*=-1;data[i+4]*=-1;data[i+5]*=-1;
        }
      }
    }
    gl.bufferData(gl.ARRAY_BUFFER,data,gl.DYNAMIC_DRAW);
    for(let i=0;i<3;i++){gl.enableVertexAttribArray(i);gl.vertexAttribPointer(i,3,gl.FLOAT,false,36,i*12);}
    gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER,gl.createBuffer());
    gl.bufferData(gl.ELEMENT_ARRAY_BUFFER,indices,gl.STATIC_DRAW);
    function upload(data,ranges){
      gl.bindBuffer(gl.ARRAY_BUFFER,vbo);
      for(let i=0;i<ranges.length;i+=2){
        gl.bufferSubData(gl.ARRAY_BUFFER,4*ranges[i],data,ranges[i],ranges[i+1]);
      }
    }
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
      gl.uniform1i(mode,PASS_YARN_ENDS);gl.bindVertexArray(yarn);
      gl.drawArrays(gl.LINES,0,threads);
    }
    function topology(removed){
      let from=indices.length,to=0;
      if(removed){
        for(const k of removed){
          indices[k+1]=indices[k+2]=indices[k];
          from=Math.min(from,k);to=Math.max(to,k+3);
        }
      }else{from=0;to=indices.length;}
      gl.bindVertexArray(vao);
      if(to>from)gl.bufferSubData(gl.ELEMENT_ARRAY_BUFFER,4*from,indices,from,to-from);
    }
    return {upload,patch,topology,fringe,ends,clearDamage,draw(view){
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
    for(const p of parts){
      compress(p.profile);
      p.support.draw(PASS_SUPPORT);
    }
    const layers=bundle&&!heat;
    const surfacePass=heat?PASS_STRETCH:PASS_FABRIC;
    gl.enable(gl.BLEND);
    gl.blendFuncSeparate(gl.SRC_ALPHA,gl.ONE_MINUS_SRC_ALPHA,gl.ONE,gl.ONE_MINUS_SRC_ALPHA);
    if(layers){
      // Accumulate yarn in front of the opaque supports without rejecting
      // folds hidden by other folds. Shade only the nearest layer below.
      gl.depthMask(false);
      for(const p of parts)p.cloth.draw(PASS_LAYERS);
      gl.depthMask(true);
    }
    gl.colorMask(false,false,false,false);
    for(const p of parts)p.cloth.draw(layers?PASS_DEPTH:surfacePass);
    gl.colorMask(true,true,true,true);
    gl.depthFunc(gl.EQUAL);
    for(const p of parts)p.cloth.draw(surfacePass);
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
  if(binding.some(v=>v<SUPPORT_BINDING&&v>=count)||triangles.some(v=>v>=nv))throw Error("Invalid surface index");
  return {rest,uv,triangles,binding};
}

// Bake limb coordinates once for the support. Use the same planes and
// angle convention as the fitted limb, including tilted and curved sections.
function supportCoordinates(points,rings,nr,sides){
  const coords=new Float32Array(points.length/3*2),stride=9+sides;
  const along=new Float32Array(nr),axes=[];
  for(let i=0;i<nr;i++){
    const j=i*stride;
    const [x,y,z,u,v,w]=rings.subarray(j+3,j+9);
    axes.push([y*w-z*v,z*u-x*w,x*v-y*u]);
    if(i){
      const step=axes[i].reduce((d,a,k)=>d+.5*(a+axes[i-1][k])*(rings[j+k]-rings[j-stride+k]),0);
      along[i]=along[i-1]+Math.max(.0001,step);
    }
  }
  let i=0;
  for(let k=0;k<points.length;k+=3){
    const past=j=>axes[j][0]*(points[k]-rings[j*stride])+axes[j][1]*(points[k+1]-rings[j*stride+1])+axes[j][2]*(points[k+2]-rings[j*stride+2]);
    while(i&&past(i)<0)i--;
    while(i<nr-2&&past(i+1)>0)i++;
    const a=past(i),s=a/Math.max(.0001,a-past(i+1)),t=Math.max(0,Math.min(1,s));
    const at=j=>rings[i*stride+j]*(1-t)+rings[(i+1)*stride+j]*t;
    const x=points[k]-at(0),y=points[k+1]-at(1),z=points[k+2]-at(2);
    const dot=j=>x*at(j)+y*at(j+1)+z*at(j+2);
    coords[k/3*2]=Math.atan2(dot(6),dot(3))/(2*Math.PI);
    coords[k/3*2+1]=along[i]+s*(along[i+1]-along[i]);
  }
  return coords;
}

// Below the last fitted ring the leg axis points through the arch. Inset the
// static trim along its own normals instead. Accumulate across UV splits only
// once, before the first upload. The radial portion determines the winding.
function insetTrim(points,faces,skin,low){
  const WINDING_SAMPLE_M=.06,SOLE_INSET_M=.00085,ANKLE_BLEND_M=.035;
  const normals=new Map(),vertices=[];
  for(let i=0;i<points.length;i+=3){
    if(points[i+2]>=low)continue;
    const key=points[i]+","+points[i+1]+","+points[i+2];
    let n=normals.get(key);
    if(!n){n=[0,0,0];normals.set(key,n);}
    vertices[i/3]=n;
  }
  if(!normals.size)return;
  for(let i=0;i<faces.length;i+=3){
    const a=3*faces[i],b=3*faces[i+1],c=3*faces[i+2];
    if(!vertices[a/3]&&!vertices[b/3]&&!vertices[c/3])continue;
    const x=points[b]-points[a],y=points[b+1]-points[a+1],z=points[b+2]-points[a+2];
    const u=points[c]-points[a],v=points[c+1]-points[a+1],w=points[c+2]-points[a+2];
    for(let k=i;k<i+3;k++){
      const n=vertices[faces[k]];
      if(n){n[0]+=y*w-z*v;n[1]+=z*u-x*w;n[2]+=x*v-y*u;}
    }
  }
  let winding=0;
  vertices.forEach((n,j)=>{
    const i=3*j;
    if(low-points[i+2]<WINDING_SAMPLE_M)winding+=n[0]*(skin[i]-points[i])+n[1]*(skin[i+1]-points[i+1]);
  });
  const depth=winding<0?-SOLE_INSET_M:SOLE_INSET_M;
  vertices.forEach((n,j)=>{
    const i=3*j,length=Math.hypot(...n);
    if(!length)return;
    const t=Math.min(1,(low-points[i+2])/ANKLE_BLEND_M),weight=t*t*(3-2*t);
    for(let k=0;k<3;k++)skin[i+k]+=weight*(points[i+k]+depth*n[k]/length-skin[i+k]);
  });
}

function specimen(bytes,renderer,source){
  const SKIN_INSET_RATIO=.036;
  const [nv,nt,nr,sides]=new Uint32Array(bytes.buffer,0,4);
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
      skin[k]+=(rings[j+axis]-skin[k])*SKIN_INSET_RATIO;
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
      if(source.binding[a]===SUPPORT_BINDING||source.binding[b]===SUPPORT_BINDING||source.binding[c]===SUPPORT_BINDING)continue;
      ix.push(a,b,c);
    }
    visible=new Uint32Array(ix);
  }
  if(source)insetTrim(rest,faces,skin,low);
  const intact=visible.slice();
  const cloth=renderer.put(rest,visible,uv);
  const support=renderer.put(skin,faces,supportCoordinates(skin,rings,nr,sides),rest);
  const p={cloth,support,points:positions.slice(),limits,low,high};
  if(source)p.surface={rest,uv,faces:visible,intact,posed:rendered,skin,binding:source.binding};
  p.input={bytes,mesh:{positions,rest,uv,visible,binding:source?.binding}};
  p.splits=0;
  p.repair=()=>{
    p.profile=null;
    p.points.set(positions);
    if(rendered)rendered.set(rest);
    if(p.splits){
      visible.set(intact);cloth.topology(null);cloth.fringe(null,[]);
      p.splits=0;
    }
  };
  p.update=({points,vertices,ranges,fracture,skin:profile})=>{
    if(profile){
      if(p.profile?.length!==profile.length)p.profile=new Float32Array(profile.length);
      p.profile.set(profile);
    }else p.profile=null;
    p.points.set(points);
    if(fracture){
      cloth.topology(fracture.removed);
      p.edges=fracture.edges;
      p.splits+=fracture.cuts.length;
    }
    if(rendered){
      for(let j=0;j<ranges.length;j+=2){
        const end=ranges[j]+ranges[j+1];
        for(let i=ranges[j],v=i/3;i<end;i+=9,v+=3){
          rendered[v]=vertices[i];rendered[v+1]=vertices[i+1];rendered[v+2]=vertices[i+2];
        }
      }
      if(p.splits)cloth.fringe(rendered,p.edges);
    }
    cloth.upload(vertices,ranges);
  };
  return p;
}

async function start(){
  const canvas=document.querySelector("canvas"),pin=document.querySelector(".pin");
  if(matchMedia("(pointer: coarse)").matches)$("tip").textContent="Drag to pull · Tap Zoom cuff for a closer look";
  pin.style.left=pin.style.top="50%";
  const second=pin.cloneNode();
  second.className="matePin";
  pin.after(second);
  const paint=renderer(canvas,0,0,true);
  const decode=s=>Uint8Array.from(atob(s),c=>c.charCodeAt(0));
  const module=await WebAssembly.compile(decode(binary));
  const parts=fitted.map((data,i)=>{
    const bytes=decode(data);
    const source=bundle?surface(decode(bundle.surfaces[i]),new Uint32Array(bytes.buffer)[0]):null;
    return specimen(bytes,paint,source);
  });
  const top=Math.max(...parts.map(p=>p.limits[1])),bottom=Math.min(...parts.map(p=>p.limits[0]));
  const length=top-bottom,view=[0,0,-.5*(top+bottom)];
  let profile=0,scale=1,zoom=1,heat=false,held=null,pointer=null,demo=null;
  const physics=motion(module,parts.map(p=>p.input),tick,pose=>{
    const p=parts[pose.index];
    p.update(pose);
    if(pose.fracture){
      const {cuts,first}=pose.fracture;
      cuts.forEach((at,i)=>tears.broken(p,at,first&&i===0));
    }
  });
  const projection=new Float32Array(2);
  function show(){repaint=false;paint.frame(parts,heat,projection,view);}
  let repaint=false;
  const tears=bundle?tearTools(parts,module,()=>{repaint=true;physics.request();}):null;
  function resize(){
    const dpr=Math.min(devicePixelRatio,2),w=canvas.clientWidth,h=canvas.clientHeight;
    canvas.width=w*dpr;canvas.height=h*dpr;
    scale=zoom*Math.min(w/.57,h/(length*1.28));
    projection[0]=2*scale/w;projection[1]=2*scale/h;
    document.querySelector(".scale i").style.width=scale*.05+"px";
    show();
  }
  function reset(refit=true){
    demo=held=pointer=null;pin.style.display=second.style.display="none";
    for(const p of parts)p.repair();
    physics.reset(refit,profile,!!tears&&$("rip").checked);
    if(tears)tears.repaired();
    $("slip").textContent="0 mm";$("active").textContent="0";$("ms").textContent="—";$("state").textContent="Fitting";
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
    place(pin,held.part.points,held.i*3);
    if(held.mate)place(second,parts[held.mate.index].points,held.mate.vertex*3);
    else second.style.display="none";
  }
  function place(node,p,k){
    const x=scale*(view[1]+p[k]*Math.cos(view[0])-p[k+1]*Math.sin(view[0]));
    const y=-scale*(view[2]+p[k+2]);
    node.style.display="block";
    node.style.transform="translate(-50%,-50%) translate("+x+"px,"+y+"px)";
  }
  function grab(hit,roll=false,force=+$("force").value,by=null){
    if(!hit)return;
    let mate=null;
    if(by&&$("both").checked){
      const other=parts.find(p=>p!==hit.part),p=hit.part.points,i=3*hit.i;
      const mirrored=locate(-p[i],p[i+2],other);
      mate={index:parts.indexOf(other),vertex:mirrored.i,by:[-by[0],by[1],by[2]]};
    }
    physics.grab(parts.indexOf(hit.part),hit.i,force/PINCH_N,!roll,by,mate,roll);
    demo=by;
    $("slip").textContent="0 mm";
    held={...hit,mate,prior:hit.part.splits};marker();$("state").textContent="Pinched";
  }
  function release(){
    if(held)physics.release();
    held=pointer=demo=null;pin.style.display=second.style.display="none";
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
        grab(hit,e.altKey);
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
      physics.drag(dx*Math.cos(view[0])/scale,-dx*Math.sin(view[0])/scale,-dy/scale);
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
    const by=roll?[0,0,-.00135]:edge?[sign*.00024,.000325,-.000875]:[sign*.0007,0,0];
    grab(locate(sign*(edge ? .087 : .19),edge?p.high:(p.high*.73+p.low*.27),p),roll, +$("force").value,by);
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
      if(!$("both").checked){
        zoom=2.15;
        view.splice(0,3,0,-x-sign*.035,-z);
        resize();
      }
      grab(locate(x,z),false,25,[sign*.000825,0,0]);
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
  function tick(){
    const frame=physics.poll();
    if(!frame){if(repaint)show();return;}
    if(frame.current&&!frame.held&&held){
      held=demo=pointer=null;pin.style.display=second.style.display="none";
    }
    show();marker();
    if(held)$("slip").textContent=Math.round(frame.slip*1000)+" mm";
    $("state").textContent=held?(held.part.splits>held.prior?"Torn · held":"Pinched"):
      !frame.ticks?"Ready":frame.active?"Settling":"At rest";
  }
  if(bundle){
    const select=$("fabric");
    $("turn").onclick=()=>{view[0]+=Math.PI;show();marker();};
    for(const entry of bundle.fabrics)select.add(new Option(entry.name));
    let current=-1;
    async function swap(){
      const loading=$("loading");
      loading.textContent="Loading "+select.selectedOptions[0].textContent+"…";
      loading.hidden=false;
      select.disabled=true;
      try{
        const style=bundle.fabrics[select.selectedIndex];
        await paint.material(style);
        profile=style.knit;
        tears.clear();
        current=select.selectedIndex;
      }catch(error){
        if(current>=0)select.selectedIndex=current;
        throw error;
      }finally{select.disabled=false;loading.hidden=true;}
    }
    select.onchange=()=>swap().then(reset).catch(e=>{$("tip").textContent=e.message;});
    await swap();
  }
  resize();reset();new ResizeObserver(resize).observe(canvas);
  $("loading").hidden=true;
  document.querySelector("aside").inert=false;
}
if(typeof document!=="undefined")start().catch(e=>{
  $("state").textContent="Unavailable";
  $("tip").hidden=true;
  const loading=$("loading");
  loading.hidden=false;
  loading.className="failure";
  loading.textContent=e.message;
  console.error(e);
});
