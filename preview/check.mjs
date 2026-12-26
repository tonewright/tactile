// Exercise the packaged Wasm entry points without a browser or local assets.
import { readFileSync } from "node:fs";
import assert from "node:assert/strict";

async function load(path) {
  const html = readFileSync(path, "utf8");
  const encoded = html.match(/const binary="([a-zA-Z0-9+/=]+)"/)?.[1];
  assert.ok(encoded, "missing inline Wasm module");
  const { instance } = await WebAssembly.instantiate(Buffer.from(encoded, "base64"));
  return instance.exports;
}
const sim = await load(process.argv[2] ?? "target/Tactile.html");

for (const fine of [0, 1]) {
  sim.reset(fine, 1);
  const mid = Math.floor(sim.rows() / 2) * sim.around();
  function x() {
    // Read memory after positions(), which can itself grow the module's memory.
    const ptr = sim.positions();
    return new Float32Array(sim.memory.buffer, ptr + 12 * mid, 1)[0];
  }
  const rest = x();
  assert.equal(sim.grab(mid, 1), 1);
  for (let frame = 0; frame < 120; frame++) {
    if (frame < 45) sim.drag(0.00115, 0, 0);
    sim.step();
  }
  const lift = x() - rest;
  assert.ok(lift > 0.01, "the middle of the sleeve lifts under a pinch");
  assert.ok(Number.isFinite(sim.release()));
  for (let frame = 0; frame < 120; frame++) sim.step();
  assert.ok(Math.abs(x() - rest) < lift * 0.25, "a released patch recovers");
  assert.equal(sim.step(), 0, "the sleeve goes back to sleep");
}

// Headless coverage for the same Wasm ABI used by the local tear worker.
// Two triangles covering a 20 cm patch in the XZ plane, Z up.
const coords=[0,0,0,.2,0,0,.2,0,.2,0,0,.2, 0,0,1,0,1,1,0,1];
const faces=[0,1,2,0,2,3];
const ptr=sim.reserve(coords.length+faces.length);
new Float32Array(sim.memory.buffer,ptr,coords.length).set(coords);
new Uint32Array(sim.memory.buffer,ptr+coords.length*4,faces.length).set(faces);
const side=sim.prepare_tears(4);
assert.ok(side>=256);
const make=()=>sim.tear(.1,0,.1,18,40,55,2.4,3);
function readPatch(){
  const p=make();
  assert.ok(p);
  const header=new DataView(sim.memory.buffer,p,16);
  const [x,y,w,h]=[0,4,8,12].map(i=>header.getUint32(i,true));
  assert.ok(x+w<=side && y+h<=side && w*h<side*side);
  const bytes=new Uint8Array(sim.memory.buffer,p+16,w*h*4).slice();
  assert.ok(bytes.some((b,i)=>i%4===0&&b>128));
  return bytes;
}
const patch=readPatch();
assert.equal(make(),0,"a repeated tear needs no upload");
sim.mend();
assert.deepEqual(readPatch(),patch);

// The same displacement can slide under a loose grip or break the mesh
// under a firm one. These checks do not load a damage map or a renderer.
for(const fine of [0,1]){
  sim.reset(fine,1);
  assert.equal(sim.breakable(),1);
  const mid=Math.floor(sim.rows()/2)*sim.around();
  for(const pressure of [.3,3.5]){
    sim.again();
    assert.equal(sim.split_count(),0);
    assert.equal(sim.pinch_local(mid,pressure),1);
    let count=0;
    for(let i=0;i<45;i++){
      sim.drag(.002,0,0);
      sim.step();
      const next=sim.split_count();
      assert.ok(next===count||next===count+1);
      count=next;
    }
    if(pressure<1){
      assert.equal(count,0);
      assert.ok(sim.slip()>.05);
      continue;
    }
    assert.ok(count>=2&&count<=10);
    const gap=()=>Math.max(...Array.from({length:count},(_,i)=>sim.opening(i)));
    const held=gap();
    assert.ok(held>.01);
    for(let i=0;i<count;i++){
      const anchor=new Float32Array(sim.memory.buffer,sim.split_anchor(i),3);
      assert.ok(anchor.every(Number.isFinite));
      const banks=[0,1].map(side=>new Uint32Array(sim.memory.buffer,sim.bank(i,side),sim.bank_len(i,side)));
      assert.ok(banks.every(bank=>bank.length>0&&bank.every(v=>v<sim.around()*sim.rows())));
      assert.ok(banks[0].every(v=>!banks[1].includes(v)));
    }
    sim.release();
    for(let i=0;i<110;i++)sim.step();
    assert.equal(sim.split_count(),count);
    assert.ok(gap()>.0005&&gap()<held);
    sim.again();
    assert.equal(sim.split_count(),0);
  }
}

// Compare the packaged SIMD lab to the scalar reference through release and settling.
if (process.argv[3]) {
  const scalar = await load(process.argv[3]);
  const bytes = s => {
    const ptr = s.positions();
    return Buffer.from(s.memory.buffer, ptr, 12 * s.rows() * s.around());
  };
  for (const fine of [0, 1]) for (const mode of ["patch","gather","roll"]) {
    const roll=mode!=="patch";
    for (const s of [sim, scalar]) {
      s.reset(fine, 1);
      assert.equal(s.breakable(), 1);
      const mid = Math.floor(s.rows() / 2) * s.around();
      assert.equal(roll ? (mode==="roll"?s.roll_cuff:s.grab)(0, 1.5) : s.pinch_local(mid, 3.5), 1);
    }
    let contacts = 0;
    for (let frame = 0; frame < 175; frame++) {
      for (const s of [sim, scalar]) {
        if (frame < 45) s.drag(roll ? 0 : .002, 0, roll ? -.0027 : 0);
        if (frame === 82) s.release();
      }
      assert.equal(sim.step(), scalar.step());
      assert.equal(sim.indent_count(),mode==="roll"?(fine?48:32):0);
      const profile=s=>Buffer.from(s.memory.buffer,s.indents(),8*s.indent_count());
      assert.ok(profile(sim).equals(profile(scalar)));
      assert.equal(sim.contacts(), scalar.contacts());
      contacts += sim.contacts();
      assert.equal(sim.slip(), scalar.slip());
      assert.equal(sim.split_count(), scalar.split_count());
      for (let i = 0; i < sim.split_count(); i++) assert.equal(sim.opening(i), scalar.opening(i));
      assert.ok(bytes(sim).equals(bytes(scalar)), `position mismatch at frame ${frame}, fine=${fine}, mode=${mode}`);
    }
    if (roll) assert.ok(contacts > 0, "exercise contact between folds");
    else assert.ok(sim.split_count() > 0, "exercise physical fracture");
  }
}

// Local grip and damage retain the 60 Hz calibration while each half
// step produces a pose. Check all shared sample times, including release.
const reference = await load(process.argv[3] ?? process.argv[2] ?? "target/Tactile.html");
function pose(s) {
  const ptr=s.positions();
  return Buffer.from(s.memory.buffer,ptr,s.rows()*s.around()*12);
}
for (const fine of [0,1]) for (const pressure of [.4,3.5]) {
  const mid = Math.floor(sim.rows()/2)*sim.around();
  for (const s of [reference,sim]) {
    s.reset(fine,1);
    assert.ok(s.breakable() && s.pinch_local(mid,pressure));
  }
  for (let frame=0; frame<135; frame++) {
    if (frame===60) {reference.release();sim.release();}
    if (frame<45) reference.drag(.002,0,0);
    reference.step();
    for(let i=0; i<2; i++) {
      if(frame<45) sim.drag(.001,0,0);
      sim.tick();
      sim.positions();
    }
    assert.equal(sim.slip(),reference.slip());
    assert.equal(sim.split_count(),reference.split_count());
    assert.ok(pose(sim).equals(pose(reference)), `local motion mismatch at frame ${frame}`);
  }
}
