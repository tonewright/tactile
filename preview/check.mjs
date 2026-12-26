// Exercise the packaged Wasm entry points without a browser or local assets.
import { readFileSync } from "node:fs";
import assert from "node:assert/strict";

const html = readFileSync(process.argv[2] ?? "target/Tactile.html", "utf8");
const encoded = html.match(/const binary="([a-zA-Z0-9+/=]+)"/)?.[1];
assert.ok(encoded, "missing inline Wasm module");
const { instance: { exports: sim } } = await WebAssembly.instantiate(Buffer.from(encoded, "base64"));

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
