// Support-only vertices and fixed trim occupy the last two u32 indices.
const SUPPORT_BINDING=0xfffffffe;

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

// The worker and the initial static upload use the same normal and area calculation.
function vertexStream(points,indices,coord){
  const SPARSE_DIVISOR=8,MAX_UPLOAD_RANGES=12;
  const data=new Float32Array(points.length*3),baseArea=new Float32Array(points.length/3);
  const ranges=[];
  // A small pull changes the normals of its one-ring neighbors too.
  // Keep incident faces in draw order for the same rounded sums as a
  // full update. Face IDs stay stable when a split collapses triangles.
  const count=coord?points.length/3:0;
  const {first,incident}=coord?faceIndex(indices,count):{};
  const affected=new Uint8Array(count),changed=new Uint32Array(Math.floor(count/SPARSE_DIVISOR));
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
    // Merge nearby runs and bound driver calls even on scattered UVs.
    const gap=Math.ceil(count/MAX_UPLOAD_RANGES);
    let from=-1,last=-1;
    for(let v=0;v<count;v++){
      if(!affected[v])continue;
      if(from>=0&&v-last>gap){
        ranges.push(9*from,9*(last-from+1));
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
    ranges.push(9*from,9*(last-from+1));
    return true;
  }
  // Area-weighted normals and the area change relative to the authored surface.
  function update(p,initial=false){
    ranges.length=0;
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
    ranges.push(0,data.length);
  }
  update(points,true);
  const intactArea=coord?baseArea.slice():null;
  function topology(changed){
    full=true;
    if(!changed){
      baseArea.set(intactArea);
      return;
    }
    // Subtract the removed reference area too, or the area diagnostic
    // reports compression along every exposed edge.
    for(const [,a,b,c] of changed){
      const x=points[3*b]-points[3*a],y=points[3*b+1]-points[3*a+1],z=points[3*b+2]-points[3*a+2];
      const u=points[3*c]-points[3*a],v=points[3*c+1]-points[3*a+1],w=points[3*c+2]-points[3*a+2];
      const area=Math.hypot(y*w-z*v,z*u-x*w,x*v-y*u);
      for(const i of [a,b,c])baseArea[i]=Math.max(0,baseArea[i]-area);
    }
  }
  return {data,ranges,update,topology};
}

// Cut events and the vertices that expose them travel in the same packet.
function fittedStream(sim,{positions,rest,uv,visible,binding}){
  const nv=positions.length/3,intact=visible.slice(),rendered=binding?rest.slice():null;
  const stream=vertexStream(rest,visible,uv);
  const p={points:positions.slice(),stream};
  const {first:starts,incident}=faceIndex(visible,nv,binding);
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
    stream.topology(repair?null:changed);
    changed.length=0;
  }
  p.splits=0;
  p.repair=()=>{
    if(!p.splits)return;
    visible.set(intact);boundary.clear();loose.clear();
    finishCut(true);p.splits=0;
  };
  p.fracture=()=>{
    const count=sim.split_count();
    if(count===p.splits)return null;
    const cuts=[];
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
      cuts.push(Array.from(new Float32Array(sim.memory.buffer,sim.split_anchor(i),3)));
    }
    const removed=changed.map(row=>row[0]);
    finishCut();
    return {cuts,removed,edges};
  };
  p.update=()=>{
    const ptr=sim.positions();
    p.points.set(new Float32Array(sim.memory.buffer,ptr,nv*3));
    if(binding){
      for(let v=0;v<binding.length;v++){
        const i=binding[v];
        if(i>=SUPPORT_BINDING)continue;
        for(let k=0;k<3;k++)rendered[3*v+k]=rest[3*v+k]+(p.points[3*i+k]-positions[3*i+k]);
      }
    }
    if(rendered&&p.splits){
      // Blend toward the neighbours to soften jagged cuts while preserving the opening.
      // A separate pass keeps smoothing independent of traversal order.
      for(let i=0;i<rim.length;i++){
        const [a,b,c]=rim[i];
        for(let j=0;j<3;j++)smoothed[i*3+j]=.46*rendered[a+j]+.27*(rendered[b+j]+rendered[c+j]);
      }
      for(let i=0;i<rim.length;i++)for(let j=0;j<3;j++)rendered[rim[i][0]+j]=smoothed[i*3+j];
    }
    stream.update(rendered??p.points);
  };
  return p;
}
