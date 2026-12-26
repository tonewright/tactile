// SPDX-License-Identifier: GPL-3.0-or-later
// One color at a time. No invocation reads a position written by a
// different vertex of this color. Successive colors see the updated pose.
struct Params {
  knit: vec4f, // circumferential, longitudinal, stiffening, shear
  layer: vec4f, // thickness, friction, pressure, grip stiffness
  hand: vec4f,
  batch: vec4u
}
struct Vertex {
  ranges: vec4f, // face begin/end, bend begin/end
  links: vec4f, // contact begin/end, sweep type, area
  toward: vec4f,
  skin: vec4f,
  grip: vec4f,
  way: vec4f,
  pinch: vec4f,
  limit: vec4f
}
struct Face { corners: vec4f, course: vec4f, wale: vec4f }
struct Contact { corners: vec4f, share: vec4f, normal: vec4f, was: vec4f, shear: vec4f }
@group(0) @binding(0) var<uniform> params: Params;
@group(0) @binding(1) var<storage, read_write> pos: array<vec4f>;
@group(0) @binding(2) var<storage, read> vertices: array<Vertex>;
@group(0) @binding(3) var<storage, read> faces: array<Face>;
@group(0) @binding(4) var<storage, read> bends: array<vec2f>;
@group(0) @binding(5) var<storage, read> contacts: array<Contact>;
@group(0) @binding(6) var<storage, read> order: array<u32>;

// Per-invocation force and symmetric 3x3 Hessian, off-diagonal xy,xz,yz.
var<private> force: vec3f;
var<private> diagonal: vec3f;
var<private> off: vec3f;
fn push(axis:vec3f, load:f32, k:f32){
  force+=axis*load;
  diagonal+=k*axis*axis;
  off+=k*axis.xxy*axis.yzz;
}
fn tension(axis:vec3f, by:f32, area:f32, young:f32){
  let span=max(length(axis),1e-6);
  let strain=span-1.;
  let past=max(strain,0.);
  let more=params.knit.z*past*past;
  let load=(young*strain+more*past)/span;
  let across=max(load,0.);
  let wide=area*by*by;
  push(axis,-area*by*load,wide*(young+3.*more-across)/(span*span));
  diagonal+=vec3f(wide*across);
}
fn contact(normal:vec3f, delta:vec3f, shear:vec3f, depth:f32, area:f32, friction:f32, by:f32){
  let pressure=params.layer.z*area;
  let tangent=shear+(delta-normal*dot(delta,normal));
  let drag=min(params.layer.w*area,friction*pressure*depth/max(length(tangent),1e-9));
  push(normal,pressure*depth*by,(pressure-drag)*by*by);
  force-=tangent*(drag*by);
  diagonal+=vec3f(drag*by*by);
}
fn solve()->vec3f{
  let a=diagonal.x;let d=diagonal.y;let i=diagonal.z;
  let b=off.x;let c=off.y;let e=off.z;
  let p=d*i-e*e;let q=c*e-b*i;let r=b*e-c*d;
  let det=a*p+b*q+c*r;
  if(abs(det)<1e-20){return vec3f(0.);}
  let s=a*i-c*c;let t=b*c-a*e;let u=a*d-b*b;
  return vec3f(dot(vec3f(p,q,r),force),dot(vec3f(q,s,t),force),dot(vec3f(r,t,u),force))/det;
}
fn visit(slot:u32){
  let row=vertices[slot];
  let v=select(slot,u32(row.limit.y),params.batch.z!=0u);
  let base=u32(row.limit.z);
  let x=pos[v].xyz;
  let span=vec4u(row.ranges);
  diagonal=vec3f(row.toward.w);
  off=vec3f(0.);
  force=(row.toward.xyz-x)*row.toward.w;
  for(var j=span.x;j<span.y;j++){
    let f=faces[j];
    let b=pos[base+u32(f.corners.x)].xyz-x;
    let c=pos[base+u32(f.corners.y)].xyz-x;
    let area=f.corners.z;
    let course=b*f.course.y+c*f.course.z;
    let wale=b*f.wale.y+c*f.wale.z;
    tension(course,f.course.x,area,params.knit.x);
    tension(wale,f.wale.x,area,params.knit.y);
    let shear=area*params.knit.w;
    push(wale*f.course.x+course*f.wale.x,-shear*dot(course,wale),shear);
  }
  var bent=vec3f(0.);
  for(var j=span.z;j<span.w;j++){
    let bend=bends[j];
    bent+=pos[base+u32(bend.x)].xyz*bend.y;
  }
  force-=bent;
  diagonal+=vec3f(bends[span.z].y);
  if(row.limit.w>0.){
    force+=(row.pinch.xyz-x)*row.limit.w;
    diagonal+=vec3f(row.limit.w);
  }
  if(row.pinch.w>0.){
    let delta=row.pinch.xyz-x;
    let k=min(row.pinch.w,row.limit.x/max(length(delta),1e-12));
    force+=delta*k;
    diagonal+=vec3f(k);
  }else if(row.links.z>0.){
    let shortfall=row.way.w-dot(row.way.xyz,x);
    if(row.links.z==2.||shortfall>0.){push(row.way.xyz,params.hand.x*shortfall,params.hand.x);}
  }
  let deep=row.skin.w-dot(row.skin.xyz,x);
  if(deep>0.){contact(row.skin.xyz,x-row.grip.xyz,vec3f(0.),deep,row.links.w,row.grip.w,1.);}
  for(var j=u32(row.links.x);j<u32(row.links.y);j++){
    let t=contacts[j];
    let q=vec4u(t.corners)+vec4u(base);
    let gap=pos[q.w].xyz-t.share.x*pos[q.x].xyz-t.share.y*pos[q.y].xyz-t.share.z*pos[q.z].xyz;
    let depth=min(params.layer.x-dot(gap,t.normal.xyz),2.*params.layer.x);
    if(depth>0.){
      contact(t.normal.xyz,gap-t.was.xyz,t.shear.xyz,depth,t.normal.w,params.layer.y,t.share.w);
    }
  }
  pos[v]=vec4f(x+solve(),params.hand.z);
}
@compute @workgroup_size(64)
fn sweep(@builtin(global_invocation_id) id:vec3u){
  if(params.batch.w==0u){
    if(id.x<params.batch.y){visit(order[params.batch.x+id.x]);}
    return;
  }
  // The sparse tail fits one workgroup per color. Every lane, even an
  // unused one, joins each storage barrier before the next color reads.
  var begin=params.batch.x;
  for(var i=0u;i<params.batch.w;i++){
    let end=order[params.batch.y+i];
    if(begin+id.x<end){visit(order[begin+id.x]);}
    storageBarrier();
    begin=end;
  }
}
