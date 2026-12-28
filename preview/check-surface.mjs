// Inspect exactly what would be uploaded to WebGL without a browser or local materials.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { runInNewContext } from "node:vm";

const lab = {bundle: null};
runInNewContext(readFileSync(new URL("mesh.js", import.meta.url), "utf8"), lab);
runInNewContext(readFileSync(new URL("pair.js", import.meta.url), "utf8"), lab);

function sheet(n) {
  const rest = new Float32Array(3*n*n), faces = [];
  for (let i=0; i<n*n; i++) {
    rest.set([i%n, Math.floor(i/n), Math.sin(i)], 3*i);
    if (i%n && i>=n) faces.push(i-n-1,i-n,i, i-n-1,i,i-1);
  }
  return {rest, uv: new Float32Array(n*n*2), triangles: new Uint32Array(faces)};
}

const {rest, uv, triangles} = process.argv[2]
  ? lab.surface(Uint8Array.from(readFileSync(process.argv[2])), Infinity)
  : sheet(64);
function mesh() {
  const indices = triangles.slice();
  const buffer = new Float32Array(rest.length*3);
  const ranges = [];
  const gl = new Proxy({
    ARRAY_BUFFER: 1, ELEMENT_ARRAY_BUFFER: 2,
    bufferSubData(target, offset, data, from=0, len=data.length) {
      if (target !== 1) return;
      buffer.set(data.subarray(from,from+len), offset/4);
      ranges.push(len);
    }
  }, {get: (obj, key) => obj[key] ?? (() => {})});
  const display = lab.fittedRenderer(gl).put(rest,indices,uv);
  const cloth = lab.vertexStream(rest,indices,uv);
  buffer.set(cloth.data);
  const update = cloth.update;
  cloth.update = p => {update(p);display.upload(cloth.data,cloth.ranges);};
  return {indices, buffer, ranges, cloth};
}

const a = mesh(), b = mesh(), points = rest.slice();
function compare() {
  a.ranges.length = 0;
  a.cloth.update(points);
  b.cloth.topology([]); // force the reference to refresh every vertex
  b.cloth.update(points);
  assert.ok(Buffer.from(a.buffer.buffer).equals(Buffer.from(b.buffer.buffer)));
  assert.ok(a.ranges.length <= 12);
  return a.ranges.reduce((x,y) => x+y,0);
}

assert.equal(compare(),0);
points[2] += .2;
assert.ok(compare() < a.buffer.length);
for (const part of [a,b]) {
  const [x,y,z] = part.indices;
  part.indices[1] = part.indices[2] = x;
  part.cloth.topology([[0,x,y,z]]);
}
assert.equal(compare(),a.buffer.length);
points[3*triangles[1]+1] += .1;
compare();
for (let i=0; i<points.length; i+=129) points[i] += .05;
compare();
for (let i=0; i<points.length; i+=3) points[i] += .3;
assert.equal(compare(),a.buffer.length);
for (const part of [a,b]) {
  part.indices.set(triangles);
  part.cloth.topology(null);
}
compare();
points[0] += .2;
compare();

// A radial offset would move this horizontal sole sideways and expose the skin.
// Reversing the mesh must also reverse the sampled normal used for the inset.
for (const reversed of [false,true]) {
  const foot = new Float32Array([0,0,0, 1,0,0, 0,1,0, 0,0,.05, 0,1,.05, 0,0,.1]);
  const skin = foot.slice();
  for(let i=0;i<skin.length;i+=3) skin[i]+=.001;
  const faces=[0,1,2, 0,2,3, 3,2,4, 3,4,5];
  lab.insetTrim(foot,reversed?faces.reverse():faces,skin,.1);
  assert.ok(Math.abs(skin[5]-.00085)<1e-8);
  assert.equal(skin[3],foot[3]);
  assert.ok(Math.abs(skin[15]-.001)<1e-8);
}
