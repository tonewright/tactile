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
  send(structuredClone({id,recycle:reuse},{transfer:reuse.flatMap(p=>p.skin?[p.points.buffer,p.skin.buffer]:[p.points.buffer])}));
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

// Use the real transfer list at each hop. Hold a partner reply across
// another deadline and a reset. Only the clock worker may schedule ticks.
while(queue.length)consume();
const helper={},mail=[];
function port(){
  return {postMessage(data,transfer){
    const copy=structuredClone(data,{transfer});
    mail.push(()=>this.other.onmessage({data:copy}));
  }};
}
const left=port(),right=port();
left.other=right;right.other=left;
function flush(){while(mail.length)mail.shift()();}
runInNewContext(source+"\nmotionWorker()",{
  self:helper,WebAssembly,performance:{timeOrigin:0,now:()=>now}
});
helper.onmessage({data:{init:module,inputs:[null],port:right,helper:true}});
send({init:module,inputs:[null],port:left});
send({...reset,epoch:3});
const pair={...grab,mate:{index:1,vertex,by:grab.by}};
send(pair);
flush();
assert.equal(queue[0].poses.length,2);
consume();
for(let i=1;i<=38;i++){
  advance();flush();
  if(i>=8&&i<25)continue;
  if(i===25){consume();consume();flush();}
  assert.equal(queue.length,1);
  const {poses,ticks}=queue[0];
  assert.equal(ticks,i);
  assert.deepEqual(poses.map(p=>p.index),[0,1]);
  assert.deepEqual(poses[0].points,poses[1].points);
  consume();
}
advance();
advance();
assert.equal(mail.length,1);
send({...reset,refit:false,epoch:4});
flush();
assert.equal(timer,null);
assert.deepEqual(queue.map(f=>[f.epoch,f.ticks]),[[3,39],[4,0]]);
while(queue.length)consume();
// A right-only pull still works after returning the paired buffers.
send({...grab,index:1});
advance();flush();
assert.deepEqual(queue[0].poses.map(p=>p.index),[1]);
assert.equal(queue[0].held,true);
consume();
send({release:true});
advance();flush();
assert.equal(queue[0].held,false);

// Pressure samples follow the matching pose through the helper, the clock
// and buffer recycling. A reset must clear the old support on both pieces.
consume();
send({...reset,epoch:5});flush();consume();
const edge={vertex:0,by:[0,0,-.00135]};
send({...grab,...edge,roll:true,mate:{...edge,index:1}});
for(let tick=1;tick<=40;tick++){
  advance();flush();
  const [a,b]=queue[0].poses;
  assert.equal(a.skin.length,64);
  assert.deepEqual(a.skin,b.skin);
  if(tick===40)assert.ok(a.skin[1]>.0001);
  consume();
}
send({...reset,epoch:6,refit:false});flush();
assert.ok(queue[0].poses.every(p=>!p.skin));
