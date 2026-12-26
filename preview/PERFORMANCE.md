# A 120 Hz host

A frame at 120 Hz lasts 8.33 ms. The game, Overtone and cloth share the same CPU cores, GPU
and memory bandwidth. These experiments use Tactile alone on a shared Windows machine. They
exclude the game and Overtone. They cannot establish an in-game frame rate.

## Running alongside a renderer

Use one [native worker](../crates/fabric/src/worker.rs) for the active set. Submit per-tick
inputs, poll without waiting and keep drawing the last completed pose when late. The queue
accepts one batch at a time. If the worker is busy the inputs stay with the caller. Keep grab,
release and repair in order. Distribute accumulated motion over at most two catch-up ticks.
Omit sleeping pieces until new input arrives. A pose includes positions, rotations and its
matching split history. Update the index buffer and the vertices together.

Use Light for several simultaneous pieces until the target host has budget for Fine. Avoid
refitting a garment mid-drag to change resolution. Keep setup and shutdown off the render
thread. In a game capture, compare the same camera and motion with cloth disabled and enabled.
Include both a GPU-bound scene and a busy CPU scene. Track late polls, interaction latency,
host upload time, GPU frame time and frame interval p95 and p99. The current native example
measures CPU scheduling and simulation only.

Run these from the repository root. Omit the input paths for a generated sleeve.

```sh
cargo run --release --locked -p tactile-lab --example budget -- local/left-welt.bin
cargo run --release --locked -p tactile-lab --example budget -- local/left-welt.bin local/right-welt.bin
```

### Native reference

i9-13900KF, release Rust, one worker with serial output mapping, fitted lace. One warm-up
and two recorded 90-tick drags per case. Each garment receives the same action simultaneously.
Host measures successful collection and submission, excluding graphics. Worker includes stepping,
pose mapping and publishing into reusable buffers. Late polls count occasions where the preceding
result was still outstanding. A catch-up batch can span two ticks, so the last column counts worker
times above the budget for the actual number of ticks in that batch.

| Pieces and motion | Host median / p95 ms | Worker median / p95 ms | Late polls | Over budget / batches |
| --- | ---: | ---: | ---: | ---: |
| 1 Light hard pull | 0.009 / 0.013 | 0.69 / 1.09 | 0 | 0 / 180 |
| 1 Fine hard pull | 0.009 / 0.012 | 0.91 / 1.63 | 2 | 0 / 180 |
| 1 Light roll | 0.009 / 0.012 | 2.34 / 3.04 | 0 | 0 / 180 |
| 1 Fine roll | 0.009 / 0.012 | 3.76 / 4.98 | 0 | 0 / 180 |
| 2 Light hard pulls | 0.009 / 0.012 | 1.35 / 2.18 | 2 | 0 / 180 |
| 2 Fine hard pulls | 0.009 / 0.014 | 1.82 / 3.16 | 6 | 0 / 176 |
| 2 Light rolls | 0.009 / 0.013 | 4.23 / 6.87 | 2 | 0 / 178 |
| 2 Fine rolls | 0.009 / 0.013 | 5.89 / 17.67 | 68 | 21 / 132 |

### Browser worker

One dedicated worker owns the Wasm instances, pinch state, fixed clock, fracture, mapping,
area and normal calculation. Two reusable sets of transferable buffers bound outstanding
poses. When both are outstanding the worker defers mapping and retains fracture events.
Each draw consumes partial ranges in order. A newer full update can supersede an earlier
upload. Reset increments a generation so stale positions and cuts cannot reach a new fit.
The optional damage texture worker runs separately. Sleeping pieces stop requesting draws.
Hidden pages suspend the clock. After a stall the worker advances at most two fixed ticks
per wake-up and reports excess intervals as dropped. It never stretches the timestep.

Run `node preview/check-worker.mjs` after building the portable lab. The test drives the
worker with a deterministic clock, including slow presentation, buffer exhaustion, reset,
a long stall, visibility changes and quick release. The fitted local pull replay matched
the old 60 Hz live path at all 1,050 shared frames across 4, 15 and 25 N, both grids,
175 frames per case including release. This comparison checks mapped vertex bytes, slip
and split counts for equal half-frame inputs. Cuff roll and arbitrary mouse paths can
sample different grip trajectories.

The fitted lab on the same machine used release SIMD Wasm, Chrome 159, WebGL 2 on
ANGLE D3D11, a 144 Hz display, 1250 × 940 CSS pixels and the first lace style.
Run `node preview/profile.cjs target/Tactile-local.html 0 roll,hard` with the Node
path below. One warm-up and two measured trials per case. Columns show median /
p95 ms over displayed poses in ticks 3–90, followed by ranges across the two
trials. No clock intervals were dropped in this run.

| Motion | Solve | Map and mesh | Render callback | GPU draw | Tick Hz | Fresh poses/s |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Light roll | 2.1 / 3.0 | 2.3 / 3.0 | 0.4 / 0.5 | 0.27 / 0.29 | 119 | 117–119 |
| Light hard pull | 0.5 / 1.1 | 1.1 / 2.0 | 0.4 / 0.5 | 0.14 / 0.33 | 119–120 | 119–120 |
| Fine roll | 3.5 / 6.0 | 2.3 / 2.9 | 0.4 / 0.5 | 0.47 / 0.57 | 119 | 118–119 |
| Fine hard pull | 0.8 / 1.8 | 1.0 / 1.7 | 0.3 / 0.5 | 0.51 / 0.70 | 119–120 | 119–120 |

Solve and mapping share a worker. Do not add independent percentiles. The main thread
collected poses about 3.5–4.3 ms after publication at median, 7.2–7.4 ms at p95.
Refresh scheduling gave a frame interval near 14 ms at p95. These are warm measurements
under variable background load. Clock rate, presentation rate and input-to-display
latency are distinct. A 120 Hz physics clock does not guarantee a fresh pose every refresh.

## Experimental WebGPU solve

The [capture example](../crates/lab/examples/capture.rs) snapshots a held 120 Hz substep
after ticks 24, 60 and 90 of a Fine roll and a local pull. The CPU predicts motion and
prepares the skin planes, active set, grip, contact pairs and current mesh topology. A
greedy coloring separates vertices that read one another through triangles, bending or
fold contact. The [WGSL solver](solve.wgsl) performs ten nonlinear sweeps in place,
dispatching one color at a time. Each invocation accumulates the three force components
and symmetric Hessian for its point and solves the local 3×3 system. Positions stay on
the device between sweeps.

Run with Chrome and the Playwright installation described in [the lab guide](README.md).
Omit the input path to capture the generated sleeve. The six files in `target` are
overwritten on each run. Keep fitted captures private.

```powershell
cargo run --release --locked -p tactile-lab --features compute-probe --example capture -- local/left-welt.bin
$env:NODE_PATH=(Resolve-Path target/browser/node_modules).Path
node preview/gpu.cjs
```

The harness requests a high-performance adapter. Each capture uses five warm-ups and 40
recorded solves. GPU timestamps cover the compute pass only, excluding capture, graph
construction, upload, buffer reset, validation reads, mapping and rendering. With no
timestamp support the GPU columns are null. The harness also reports CPU encode time
and RMS / maximum positional error on awake points. It rejects non-finite motion, no
movement or more than 0.05 mm deviation from the same-order CPU reference.

Chrome 159, NVIDIA RTX 4090, fitted lace, release Rust capture. Error columns are
maximum distances in mm after a single substep.

| Case | Active | Splits | Dispatches | GPU median / p95 ms | vs colored CPU | vs production CPU |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Roll 24 | 710 | 0 | 40 | 0.33 / 0.33 | 0.00012 | 0.065 |
| Roll 60 | 1,332 | 0 | 110 | 1.44 / 1.70 | 0.00575 | 0.284 |
| Roll 90 | 1,378 | 0 | 100 | 1.31 / 1.51 | 0.00012 | 0.771 |
| Pull 24 | 121 | 0 | 40 | 0.26 / 0.33 | 0.00006 | 0.054 |
| Pull 60 | 240 | 5 | 60 | 0.46 / 0.46 | 0.00006 | 0.069 |
| Pull 90 | 588 | 10 | 60 | 0.66 / 0.72 | 0.00007 | 0.055 |

The colored Rust reference uses identical groups and a fixed sweep count. The production
solver sweeps outward from the hand, skips converged work and can stop early. The larger
differences from production warrant trajectory tests before a backend change. The probe
does not advance a full trajectory on the GPU, detect collisions, choose breaks, or update
a game's render buffers. It exercises already split geometry. It is separate from the
normal lab and is never enabled in the game by these commands.

## Live WebGPU worker

The [live driver](compute.js) feeds each solved pose back into the next 120 Hz tick.
Rust/Wasm owns prediction, skin and fold contact detection, grip history, friction,
sleep, damage, splitting and mesh mapping. WebGPU solves the nonlinear elasticity,
bending, grip and contact equations for ten sweeps. One worker batches moving pieces
of the same material by color. Consecutive final colors with at most 64 points apiece
share a workgroup with a storage barrier between colors. Faces and bends stay resident
between topology changes. Only awake points carry dynamic constraint rows.

The worker makes one submission and one asynchronous position readback per active tick.
If mapping would run into the next deadline, it can overlap that mapping with the next
submission. Under pressure it can skip an intermediate publication. The last pose
always flushes. This trades visible cadence and some input latency for physics time.
A per-submission marker detects stale reads. Failed results finish on CPU at the same
integration phase. Only the lab supplies a WebGPU driver. The native worker uses CPU.

### Two Fine stockings under contention

Windows, i9-13900KF, RTX 4090, Chrome 159.0.8154.113 headless, WebGL 2 via ANGLE
D3D11, release SIMD Wasm, 1250 × 940, first fitted lace style. See the [commands](README.md#frame-measurements).
One warm-up and two measured trials per case. The WebGPU 32-draw run was repeated, giving
four trials for that row in each motion. Each trial measures the active drag in ticks
3–90. Rates use worker completion times and displayed frames separately. Times are
median / p95 in ms over collected poses. An extra offscreen WebGL 2 context submitted
32 or 52 blended 1920 × 1080 fragment workloads per frame at 119–121 Hz. Its measured
cost is the competing column. No other workload was controlled on this shared machine.

| Motion | Solver | Competing ms | Worker solve ms | Physics Hz | Fresh draws/s | Skipped ticks per trial |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| Roll | CPU | — | 4.5 / 7.5 | 115–118 | 98–102 | 0–2 |
| Roll | WebGPU | — | 5.5 / 7.0 | 120 | 99–100 | 0 |
| Roll | CPU | 3.12 | 4.2 / 6.9 | 119 | 101–106 | 0 |
| Roll | WebGPU | 3.12 | 6.5–6.8 / 9.4–11.0 | 116–120 | 69–91 | 0–3 |
| Roll | CPU | 5.08 | 4.3 / 9.3 | 107–119 | 83–98 | 0–9 |
| Roll | WebGPU | 5.08 | 6.9 / 14.0 | 110–114 | 69–75 | 3–7 |
| Hard pull | CPU | — | 1.0 / 1.9 | 120 | 119–120 | 0 |
| Hard pull | WebGPU | — | 4.4 / 6.7 | 120 | 104–110 | 0 |
| Hard pull | CPU | 3.12 | 1.0 / 1.9 | 119–120 | 119–120 | 0 |
| Hard pull | WebGPU | 3.12 | 4.4–4.6 / 6.8–7.2 | 120 | 102–116 | 0 |
| Hard pull | CPU | 5.08 | 1.2 / 2.3 | 120 | 118–119 | 0 |
| Hard pull | WebGPU | 5.08 | 4.9 / 8.1 | 119–120 | 108–117 | 0 |

The paired roll without synthetic load used 1.31 / 1.97 ms in the compute pass.
Worker preparation cost 1.5 / 3.1 ms, submission preparation 0.3 / 0.4 ms and the
interval from submission to mapped result 3.2 / 4.1 ms. The latter includes GPU work
and can overlap visible mesh mapping (2.8 / 3.9 ms). With 5.08 ms of competition,
the wait climbed to 4.9 / 10.9 ms. On hard pulls, rebuilding static rows on splits
took the p95 upload to about 3 MiB. The solve includes preparation through commit,
including overlapped mapping where applicable. Do not sum those overlapping costs.
The render callback took 0.3–0.5 ms at median in the 5.08 ms WebGPU trials.

The roll has no dependable 8.33 ms margin. Faster bursts can recover a late step, and
different background CPU activity can change the ranking. Keep CPU as the default.
These short two-piece trials do not cover sustained play, inter-garment collision,
a native graphics queue, Overtone or the game's work. Prioritize a device-resident
contact and pose path before adding more garments to a GPU budget.

### Trajectory checks

[check-compute.cjs](check-compute.cjs) compares one piece against the same piece
in slot two, then slot one as its batch changes. Every tenth tick, including after
release, the sampled mapped coordinates matched exactly here. Against production CPU,
peak sampled RMS distances were 0.046 mm on the generated sleeve, 0.840 mm for the
fitted hard pull and 2.608 mm on the fitted cuff roll. Both fitted hard pulls on
the reference side reached ten splits. The first appeared at tick 30 on CPU and
32 on WebGPU. Neither roll tore. The GPU hard pull and roll settled at ticks 193
and 192 respectively after release at 165. Colored ordering and a fixed sweep count
can change the path. Do not rely on exact CPU replay or identical fracture timing.
