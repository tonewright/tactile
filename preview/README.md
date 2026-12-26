# Knit lab

`python preview/build.py` embeds the release Wasm module and WebGL 2 view in one HTML file.
The default build uses SIMD. Pass `--scalar` for the reference build. To compare them, save the
scalar output as `target/Tactile-scalar.html`, rebuild normally, then run
`node preview/check.mjs target/Tactile.html target/Tactile-scalar.html`.
There is no server, runtime package install or network request. The generated synthetic example is
suitable for regression tests. Use Side pull and Cuff roll to replay a motion at fixed simulation steps.
The [120 Hz worker](PERFORMANCE.md) advances the simulation separately from the browser's paint loop.
Fine simulation uses 48 samples around and a 6.5 mm row pitch.
The lighter option uses 32 and 9 mm. Grip and resolution changes refit the specimen. Force applies on press.

## Live compute

**GPU solver** requests WebGPU in the simulation worker. The label shows the actual
backend. A missing adapter, rejected result or device failure selects the CPU worker.
Hover the fallback label for the reason. The measured tick rate updates during motion.
The target stays at 120 Hz. Slow frames can reuse a pose, and the worker limits catch-up.

**Both legs** mirrors the next fitted sample motion, including Hard pull. Interactive
pointer grabs still select one side. Select **Fine simulation** for the dense grid.
Pass `--gpu` to the build command to write `target/Tactile-GPU.html` with these options
preselected. Keep a GPU build made from local specimens private too.

## Fitted specimens

```sh
python preview/build.py --pair local/left.bin local/right.bin
cargo run --release --locked -p tactile-lab --example measure -- local/left.bin
```

Open `target/Tactile-local.html`. The two sides have independent state. Drag either side, use the wheel
to zoom, right-drag to rotate and Shift-drag to pan. The display uses the actual rest triangles with a
procedural knit and an inset copy of the rest surface for the visible support. Simulated contact uses
fitted measurements. Picking is a projected vertex approximation. The benchmark selects a side and cuff
on an upright pair centred around X = 0. Check that those picks suit a different pose.

The lab accepts trusted, already fitted inputs only. Each file is a contiguous sequence of little-endian
32-bit words. Use metres, Z up, the same coordinate system for both pieces and equal radial sample counts
on every ring.

| Contents in order | Words |
| --- | --- |
| Vertex, triangle, ring and radial sample counts | 4 unsigned integers |
| Unit direction of gravity | 3 floats |
| Rest positions, welded | 3 floats per vertex |
| Zero-based triangle indices | 3 unsigned integers per triangle |
| Rings from cuff down | Centre, two cross-section axes (9 floats total), then radial reach floats as in `tactile_fabric::Ring` |

This lab format is internal and unversioned. The generated HTML contains the supplied geometry.
Keep private inputs and fitted outputs in ignored directories. No user meshes ship in the repository.

## Benchmark protocol

The native `measure` example discards a warm-up trial, checks finite mapped positions and times five runs of
240 fixed steps per case. Each printed phase covers 30 frames per trial. Late samples are frames 210
through 239. Mapping is deliberately forced even at rest. The browser skips sleeping pieces. Native
timings exclude the graphics driver and the browser. Browser Solver excludes output mapping and drawing.

## Local materials and UV seams

The paired lab can draw a separate render mesh on the simulated points. This preserves the UV seams
of the original model and lets several materials use one simulation. Supply local inputs like this.

```sh
python preview/build.py --pair local/left.bin local/right.bin --swatches local/swatches.json
```

The example below names files relative to the JSON file. All three PNG maps use the same material UVs.
Thread is the display color, coverage uses the alpha channel, relief uses red and green for tangent
normal perturbations and alpha for the strength of the highlight.

```json
{
  "surfaces": ["left.surface", "right.surface"],
  "materials": [
    {"name": "Lace", "knit": "lace", "thread": "thread.png", "coverage": "mask.png", "relief": "normal.png"}
  ]
}
```

Each surface starts with two unsigned 32-bit counts for render vertices and triangles, followed by
these contiguous little-endian arrays in order.

1. Rest positions as three floats per render vertex in the same space as the simulation.
2. Material UVs as two floats per render vertex with V starting at the top.
3. Render triangles as three unsigned 32-bit render indices per triangle.
4. One unsigned 32-bit simulation vertex per render vertex. UV splits share the same displacement.
   Use 0xffffffff for fixed trim. A triangle containing 0xfffffffe is visible only on the support.

The fitted pair uses `Garment::pinch_local` on pointer down. **Cuff pinch** lets the rest of the
opening respond through knit tension. **Cuff roll** deliberately sweeps the entire opening using
`Garment::pinch`. Use **Zoom cuff** to inspect the gather. The fitted view estimates opacity from
coverage, area change and viewing angle. Overlaps accumulate attenuation before shading the nearest
surface. This approximates the inner layers with a darker thread color. Fine mode adds filtered shadows
from a single light. Each style can select a mechanical preset via `knit` (stocking, lace, sheer or fishnet).
Changing style, grip or resolution resets the pair. Replaying a motion reuses its fitted geometry.
Slip is cumulative travel under the finger weighted by the load at each contact. It can exceed net
displacement if the hand changes direction. The browser decodes a set on selection, so a high-resolution set may
briefly pause the view. The build embeds private PNGs in the output just as it embeds the mesh.

## Frame measurements

The optional browser benchmark needs installed Chrome and Node with playwright-core available.
For an isolated install, run the following in PowerShell from the repository root.

```powershell
npm install --prefix target/browser playwright-core
$env:NODE_PATH=(Resolve-Path target/browser/node_modules).Path
node preview/profile.cjs target/Tactile-local.html
```

Run these optional GPU checks on a WebGPU-capable machine. The first uses the
generated sleeve. The fitted trajectory check expects a pair centred on the lab picks
and a material which tears on the 25 N pull. The last line adds competing WebGL work.

```powershell
node preview/check-compute.cjs
node preview/check-compute.cjs target/Tactile-local.html
node preview/profile.cjs target/Tactile-local.html 0 roll,hard --both --fine --gpu
node preview/profile.cjs target/Tactile-local.html 0 roll,hard --both --fine --gpu --load=32
```

Omit `--gpu` for the CPU control on a default build. Use `--load=N` for 1–64 full-screen
draws per competing frame. Record the reported time and cadence. The same draw count
can have very different costs across devices. The benchmark fails on CPU fallback or
a missing second piece when both are requested on WebGPU.

Append a zero-based style index to profile a different material. The benchmark opens the packaged file
at 1250 by 940 CSS pixels. Optionally append a comma-separated selection such as `roll,hard,edge`.
One warm-up and two recorded trials per action cover ticks 3 through 90 of the drag. The number of
displayed poses varies with refresh and load. Reset is excluded. Solve and map run on the worker.
Map includes preparing normal, area and topology data. CPU covers the main animation callback,
including buffer uploads and draw submission. Age is time from publication to main-thread collection.
GPU uses elapsed queries over draw passes where supported. These costs overlap. The final triples
give estimated physics and draw rates for each trial, then missed clock intervals.
See [performance notes](PERFORMANCE.md) for the current results. The historical measurements
below used 60 Hz, with simulation and mapping on the main thread.
The buffer column sums `bufferSubData` payloads in KiB per callback, including changes to indices
and yarn ends. It excludes texture uploads and allocation.
Intervals are browser animation timestamps between rendered frames. These include the refresh cadence.
They do not measure display latency. Record the browser, graphics adapter, CPU, refresh rate and load.

### Updating the render mesh

For pulls moving up to one eighth of the mapped vertices, the renderer recalculates normals and
areas only for moved vertices and their immediate neighbors. It stores face lists at fitting time
and sums in the original triangle order. Nearby ranges are merged to bound vertex uploads to 12
calls per piece. A split, repair or wider movement uses a full refresh. At rest an unchanged mesh
needs no vertex upload. Run `node preview/check-surface.mjs` to compare the resulting buffer bytes
with a full refresh across deformation, cutting and repair. Pass a local `.surface` path to exercise
a particular mesh.

## Pulling a hole in the fitted pair

With authored UVs supplied by `--swatches`, leave **Grab** and **Pull to rip** on. Pull the
middle of a stocking sideways and hold. Increase **Pinch force** if the fabric slips. Let go
to see the opening recoil, then grab one of its edges. The default pressure is 15 N. A weak
press or short tug may leave the knit intact. **Hard pull · 25 N** replays a fixed pressure and
trajectory on the first leg. Turn **Pull to rip** off to replay it with an intact grid. The
force slider applies to your grabs. Cuff roll uses the separate whole-opening control.

Physical splits persist through release, rotation and re-grabbing. Starting another sample,
changing style, grip, resolution or the fracture switch, clearing physical damage or resetting
the pair restores the mesh. The lab keeps no damage across reloads. **Snag** and the **Tear**
tool remain visual. Tap to mark a snag or drag up to 80 mm to extend its ladders through five
stages. Clear repairs purely visual marks in place. A manual mark does not weaken the mesh.

The first mark or physical break starts a worker for optical detail. It solves the rest directions
once per side and returns changed pixel rectangles. It serializes edits and clears. Old replies
are ignored after reset. The display uploads patches and refreshes mipmaps once per dirty
leg per draw. Hover over the tear count to see the last worker time and transfer size.
Only the supplied fitted surface has an authored UV atlas. The synthetic sleeve and pairs
without swatches retain their motion controls.

The browser benchmark includes `intact` and `hard` for the same 25 N replay on swatch builds.
It checks that only the second run opens a hole. Run the native force sweep with
`cargo run --release --locked -p tactile-lab --example rupture`. Optionally append
`-- local/left-welt.bin` for a fitted leg. It reports first failure frame, split count,
peak and residual gap, slip, ordinary moving solver median/p95 and the worst split step.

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
