// Run the actual worker loop with a deterministic clock and real buffer transfers.
import { readFileSync } from "node:fs";
import { runInNewContext } from "node:vm";
import assert from "node:assert/strict";

const html=readFileSync(process.argv[2]??"target/Tactile.html","utf8");
const encoded=html.match(/const binary="([a-zA-Z0-9+/=]+)"/)[1];
const module=new WebAssembly.Module(Buffer.from(encoded,"base64"));
const source=readFileSync(new URL("motion.js",import.meta.url),"utf8");
let now=0,timer;
const queue=[],self={};
runInNewContext(source+"\nmotionWorker()",{
  async createCompute(){
    if(!device)throw Error("No adapter");
    return device;
  },
  self,WebAssembly,performance:{timeOrigin:0,now:()=>now},
  setTimeout(fn,delay){return timer={at:now+delay,fn};},
  clearTimeout(){timer=null;},
  postMessage(frame,transfer){queue.push(structuredClone(frame,{transfer}));}
});
const send=data=>self.onmessage({data});
function advance(delay=0){
  assert.ok(timer,"expected a scheduled tick");
  now=timer.at+delay;
  timer.fn();
}
function consume(){
  const {id,reuse}=queue.shift();
  send(structuredClone({id,recycle:reuse},{transfer:reuse.map(p=>p.points.buffer)}));
}
send({init:module,inputs:[null]});
const sim=new WebAssembly.Instance(module).exports;
sim.reset(0,1);
const vertex=sim.around()*Math.floor(sim.rows()/2);
const grab={grab:true,vertex,serial:1,index:0,force:1,by:[.000575,0,0]};
const reset={reset:true,epoch:1,refit:true,fine:0,grip:1};
send(reset);consume();
send(grab);
assert.ok(sim.grab(vertex,1));
// A renderer that consumes at 60 Hz, then stalls for 20 ticks. No unbounded
// messages, no lost travel, exactly the same state on the first new packet.
for(let tick=1;tick<=210;tick++){
  if(tick<=90)sim.drag(...grab.by);
  if(tick===165)sim.release();
  const count=sim.tick();
  if(!timer){assert.ok(tick>165&&count===0);break;}
  advance();
  assert.ok(queue.length<=2);
  if(tick>=20&&tick<40)continue;
  if(tick===40)consume();
  const last=queue.at(-1);
  assert.equal(last.ticks,tick);
  assert.equal(last.skipped,0);
  assert.equal(last.slip,sim.slip());
  const ptr=sim.positions(),points=last.poses[0].points;
  assert.ok(Buffer.from(points.buffer).equals(Buffer.from(sim.memory.buffer,ptr,points.byteLength)));
  if(tick%2===0)while(queue.length)consume();
}

while(queue.length)consume();
send(reset);consume();send(grab);
advance(500);
assert.equal(queue[0].ticks,2);
assert.ok(queue[0].skipped>=57);
send({hidden:true});assert.equal(timer,null);
now+=5000;send({hidden:false});advance();
assert.equal(queue[1].ticks,3);
assert.equal(queue[1].skipped,queue[0].skipped);
// Reset while both buffers are in flight. Publishing resumes on return.
send({...reset,epoch:2,refit:false});
assert.equal(timer,null);
consume();
assert.equal(queue.at(-1).epoch,2);
assert.equal(queue.at(-1).ticks,0);
while(queue.length)consume();
send({...grab,by:null});
send({drag:[.001,0,0]});send({release:true});advance();
assert.equal(queue[0].held,false);
while(timer){
  while(queue.length)consume();
  advance();
  assert.ok(queue[0].ticks<700);
}
assert.equal(queue[0].active,0);

// A missing adapter must not swallow a grab queued during initialization.
while(queue.length)consume();
let device=null;
const flush=()=>new Promise(resolve=>setImmediate(resolve));
send({...reset,epoch:3,gpu:true});
send(grab);
await flush();
assert.equal(queue.shift().reason,"No adapter");
consume();
advance();
assert.equal(queue[0].ticks,1);
consume();

// Interrupt one pending step. Keep the CPU fallback, a queued release
// and the next reset in order, even while the pacer fires again.
let resume,closed=false;
device={
  async solve([{sim}]){
    assert.ok(sim.prepare_compute(0,0,0,0,0));
    await new Promise(resolve=>resume=resolve);
    assert.ok(sim.complete_compute(false)<0);
    throw Error("Lost device");
  },
  close(){closed=true;}
};
send({...reset,epoch:4,gpu:true});send(grab);
await flush();
assert.equal(queue.shift().backend,"WebGPU");
consume();
advance();
send({release:true});
advance();
assert.equal(queue.length,0);
send({...reset,epoch:5});
resume();
await flush();
assert.ok(closed);
assert.equal(queue.shift().reason,"Lost device");
assert.equal(queue[0].ticks,1);
assert.equal(queue[1].epoch,5);
assert.equal(queue[1].ticks,0);
assert.equal(timer,null);
