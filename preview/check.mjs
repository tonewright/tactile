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
