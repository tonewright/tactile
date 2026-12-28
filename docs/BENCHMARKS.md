# A 120 Hz host

A 120 Hz frame lasts 8.33 ms. The simulation shares CPU time and memory bandwidth with its host.
These measurements used a standalone lab. A game needs its own measurements of the frame interval,
rendering time and remaining budget.

## Reproduce the workload

Run these commands from the repository root with the pinned Rust toolchain. All three default to a
generated sleeve. The fitted measurements below used separate local inputs. Use them to compare
workloads and identify expensive steps. Expect different numbers on your own meshes.

| Command after `cargo run --release --locked -p tactile-lab --example` | What it measures |
| --- | --- |
| `measure` | Time to step the solver and to map the result to the surface at 60 Hz |
| `budget` | A host polling a native worker at 120 Hz, including busy frames |
| `rupture` | Pulling until the first split and measuring the opening |

[Preparing a fitted pair](../preview/README.md#fitted-specimens) explains the optional input format.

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
Add `--serial` for one thread and `--gather` to reproduce the original cuff motion
in the native benchmark. By default the cuff case now uses the guided roll.

```sh
cargo run --release --locked -p tactile-lab --example budget -- local/left-welt.bin
cargo run --release --locked -p tactile-lab --example budget -- local/left-welt.bin local/right-welt.bin
```

### Original single-thread reference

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

The fitted lab assigns each garment to a dedicated worker. One clock sends the same
fixed step count to both, then publishes them together. The second worker sleeps when
its piece is inactive. Each owns its Wasm state, fracture, mapping and mesh calculation. Two reusable sets of transferable buffers bound outstanding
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

The earlier single-piece run on the same machine used release SIMD Wasm, Chrome 159, WebGL 2 on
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

## Paired CPU workers

On the same Windows i9-13900KF, release Rust and two fitted Fine lace stockings,
the paced benchmark ran with and without `--serial` in the same build. Both runs
gave 20 total splits on the hard pulls and none on rolls. A repeated serial run
can vary with system load. Catch-up makes these batch times different from isolated
single ticks. The render thread never waits for the second job.

| Motion | Threads | Host median / p95 ms | Worker median / p95 ms | Late polls | Over budget / batches |
| --- | ---: | ---: | ---: | ---: | ---: |
| Hard pulls | 1 | 0.014 / 0.023 | 1.97 / 6.61 | 6 | 1 / 176 |
| Hard pulls | 2 | 0.007 / 0.018 | 0.77 / 1.33 | 2 | 0 / 180 |
| Cuff rolls | 1 | 0.008 / 0.022 | 7.27 / 15.64 | 59 | 8 / 125 |
| Cuff rolls | 2 | 0.009 / 0.016 | 3.50 / 4.74 | 0 | 0 / 180 |

The fitted lab comparison used Chrome 159 on the RTX 4090, release SIMD Wasm,
1250 × 940, first lace style and `0 roll,hard --both --fine --load=52`. A separate
WebGL context consumed 5.07 ms per competing frame at about 120 Hz. Both tests used
one warm-up and two measured drags, ticks 3–90. The baseline was the CPU setting
of e82cea5. The paired version measures the time through both completed meshes,
including worker communication, before publishing.

| Motion | Earlier ticks/s | Earlier draws/s | Paired ticks/s | Paired draws/s | Paired work median / p95 ms |
| --- | ---: | ---: | ---: | ---: | ---: |
| Hard pulls | 120 | 119–120 | 120 | 118–119 | 1.6 / 3.3 |
| Cuff rolls | 117–119 | 92–104 | 120 | 118 | 5.7 / 8.1 |

These are short tests. A separate paired roll run without synthetic graphics load saw
9.3 ms work at p95, 119 ticks/s and 112–118 draws/s. The two threads can overlap
independent garments, but they still compete with other CPU work. Check the target
game before raising quality defaults. These timings use the original gathered cuff motion.

## Guided cuff roll

Same Windows i9-13900KF and RTX 4090, release Rust and two fitted Fine lace stockings.
Using the paced two-thread example above, host median / p95 was 0.010 / 0.014 ms.
Worker median / p95 was 2.53 / 5.08 ms. All 180 measured batches completed within
budget with no late polls or splits. Light worker time was 1.71 / 2.94 ms.

Two runs of the paired Chrome 159 test above with the guided roll, release SIMD Wasm,
1250 × 940 and the same 5.07 ms competing WebGL pass gave the following results.
Each run used a warm-up and two measured drags. No simulation ticks were skipped.

| Motion | Ticks/s | Fresh draws/s | Work median / p95 ms | Main callback p95 ms |
| --- | ---: | ---: | ---: | ---: |
| Roll | 119 | 118–119 | 4.3 / 6.6 | 0.8 |
| Roll repeat | 119 | 119 | 4.3 / 6.8 | 0.9 |
| Hard pull | 120 | 74–107 | 2.2 / 3.6 | 0.8 |
| Hard pull repeat | 120 | 118–119 | 2.3 / 3.5 | 0.7 |

Presentation varied even with spare worker time. During the first hard pull test the
competing context also slowed to 86–112 Hz. Roll draw intervals reached 14 ms at p95
in both runs. These results leave the in-game frame budget open.

## Local propagation and compression

Windows i9-13900KF, RTX 4090, release Rust and the same two fitted lace stockings,
one warm-up and two measured simultaneous 90-tick drags per run. Both native runs used
the default pair of workers and the same 120 Hz clock. These timings include the
support profile. No splits occurred on rolls. The hard pulls gave 20 total Fine splits.

| Roll | Host median / p95 ms | Worker median / p95 ms | Late polls | Over budget / batches |
| --- | ---: | ---: | ---: | ---: |
| Light | 0.010 / 0.019 | 1.25 / 2.54 | 0 | 0 / 180 |
| Light repeat | 0.011 / 0.019 | 1.30 / 3.17 | 0 | 0 / 180 |
| Fine | 0.010 / 0.026 | 1.98 / 6.73 | 5 | 2 / 175 |
| Fine repeat | 0.011 / 0.017 | 1.80 / 4.14 | 1 | 1 / 180 |

Chrome 159, ANGLE D3D11, release SIMD Wasm, 1250 × 940 and the same 5.07 ms
competing graphics pass. The first two runs used `0 roll,hard --both --fine --load=52`.
The last run exercised both grids with `0 roll --both --load=52`. Ranges cover the two
measured drags per case. Skips are summed across both drags.

| Motion | Ticks/s | Fresh draws/s | Work median / p95 ms | Main p95 ms | Skipped ticks |
| --- | ---: | ---: | ---: | ---: | ---: |
| Fine roll | 109–118 | 100–114 | 3.6 / 12.5 | 0.9 | 7 |
| Fine roll repeat | 119 | 118–119 | 3.5 / 6.6 | 1.0 | 0 |
| Light roll | 119–120 | 118–119 | 3.2 / 4.5 | 1.1 | 0 |
| Fine roll after Light | 112–118 | 98–117 | 5.0 / 11.4 | 1.1 | 5 |
| Fine hard pull | 120 | 120 | 2.3 / 4.2 | 0.8 | 0 |
| Fine hard pull repeat | 120 | 115–119 | 2.5 / 4.5 | 0.8 | 0 |

The slower worker's Fine roll solve p95 ranged from 3.4 to 4.7 ms and mapping p95
from 3.1 to 5.3 ms. These percentiles need not occur together. The slowest runs
exceeded the 8.33 ms frame interval. There is no consistent Fine headroom guarantee.
Keep Light as the fitted default and measure the native host before spending more of
its frame budget. Include a long hold, release, regrip and simultaneous camera motion.

## Earlier fitted lab measurements

These runs used 60 Hz with simulation and mapping on the main thread. See the
[frame measurements](../preview/README.md#frame-measurements) for the profiler and units.

### Reference run for physical tearing at `e901c6a`

Chrome 159 (ANGLE D3D11), RTX 4090, i9-13900KF, release Wasm on one browser thread,
separate optical worker, shared machine, 1250 × 940, first fitted lace style. Each cell gives
median / p95 milliseconds over 88 moving frames. Both runs use the same 25 N side pull.
The first worker fit and reset are outside these warm measurements.

| Grid | Fracture | Solver | CPU callback | GPU draw |
| --- | --- | ---: | ---: | ---: |
| Light | Off | 0.90 / 2.10 | 2.80 / 4.00 | 0.46 / 1.02 |
| Light | On | 1.80 / 3.10 | 3.90 / 5.30 | 0.59 / 1.38 |
| Fine | Off | 1.50 / 3.40 | 3.50 / 5.30 | 0.53 / 1.03 |
| Fine | On | 3.30 / 6.10 | 5.30 / 8.50 | 0.65 / 1.86 |

The torn motion changes the number of moving points. These are end-to-end comparisons of
the two callback workloads. The existing Fine full cuff roll still took 16.50 / 21.50 ms
on the CPU. Frame intervals for the hard pull reached about 21 ms at p95 in both modes.

### SIMD and partial mesh updates

Two comparisons with `e901c6a` on the same machine and fitted pair as above. Each column gives
median / p95 CPU callback time in milliseconds over 88 moving frames. The first run used the old
build first. The second started with the optimized lab after cleanup of the face indexing code.
Background load varied. Both runs kept the same physics, material, shadow and resolution settings.
The hard pull uses 25 N with fracture enabled.

| Motion | Previous 1 | Optimized 1 | Previous 2 | Optimized 2 |
| --- | ---: | ---: | ---: | ---: |
| Light cuff pinch | 2.50 / 3.90 | 2.20 / 2.60 | 2.10 / 3.20 | 1.20 / 2.10 |
| Light side pull | 2.40 / 3.40 | 1.80 / 3.00 | 2.10 / 3.50 | 1.10 / 2.20 |
| Light cuff roll | 7.30 / 10.40 | 6.60 / 7.80 | 7.80 / 9.60 | 4.20 / 5.80 |
| Light intact control | 2.50 / 4.90 | 1.90 / 2.70 | 2.40 / 3.80 | 1.00 / 1.50 |
| Light hard pull | 3.10 / 5.20 | 2.40 / 4.10 | 2.70 / 5.00 | 1.50 / 2.40 |
| Fine cuff pinch | 3.90 / 6.20 | 2.30 / 4.80 | 3.90 / 6.20 | 1.40 / 2.70 |
| Fine side pull | 3.30 / 5.20 | 2.10 / 3.90 | 3.10 / 4.50 | 1.00 / 2.10 |
| Fine cuff roll | 15.90 / 22.20 | 10.60 / 14.40 | 15.70 / 21.40 | 6.90 / 11.30 |
| Fine intact control | 3.50 / 5.50 | 2.00 / 3.40 | 3.30 / 5.60 | 1.30 / 1.90 |
| Fine hard pull | 5.30 / 8.10 | 3.40 / 5.20 | 4.60 / 7.60 | 1.90 / 3.00 |

On the Fine hard pull, median buffer traffic dropped from 574 to 148 KiB per moving frame.
Split frames still refresh the full mesh and can reach 657 KiB at p95 across the motion.
The full roll still uploads 573 KiB. Its Fine solver p95 fell from 18.7 to 8.9 ms in the
second comparison. The optimized roll's frame interval p95 was about 21 ms on the 144 Hz display.
Allow time for browser scheduling and presentation in addition to the measured callback.

A separate Node replay checked every mapped position against the previous release build for
175 frames per action (cuff pinch, side pull, roll and hard pull) at both resolutions. All
1,400 frames matched byte for byte. The Fine roll had 1,099 / 3,648 moving points and
502 / 978 active contacts (median / p95 over the 45 drag steps). The Fine hard pull had
280 / 596 moving points and 0 / 0 active layer contacts.

For native Rust, the fitted `measure` example used the same i9, a release build, one Rayon thread
and affinity to one logical CPU. Two runs in opposite order gave Fine side drag solver medians
of 0.24–0.25 ms before and 0.20 ms after, with p95 of 3.55–3.59 and 3.41–3.46 ms respectively.
Fine edge drag p95 changed little (4.18–4.20 to 4.04–4.17 ms). Native builds already use
Contour's four-lane implementation on x86-64.
