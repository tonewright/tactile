# Knit Studio

[Download the fitted demo](https://github.com/tonewright/tactile/releases/download/v0.1.0/Knit-Studio.html)
or get the [web bundle and checksums](https://github.com/tonewright/tactile/releases/tag/v0.1.0).
The default source build generates a sleeve for testing without any external models.

The offline lab uses the [Lumen v0.13.0 tokens](https://github.com/tonewright/lumen/blob/v0.13.0/styles/tokens.css).
The [pinned tokens](lumen.css) and [control styles](lumen) are embedded directly. Native HTML inputs handle keyboard interaction without a runtime dependency on React.
When updating Lumen, copy the tagged CSS unchanged and check the sleeve, material selector and cuff controls.

`python preview/build.py` embeds the release Wasm module and WebGL 2 view in one HTML file.
The default build uses SIMD. Pass `--scalar` for the reference build. To compare them, save the
scalar output as `target/Tactile-scalar.html`, rebuild normally, then run
`node preview/check.mjs target/Tactile.html target/Tactile-scalar.html`.
There is no server, runtime package install or network request. The generated synthetic example is
suitable for regression tests. Use Side pull and Cuff roll to replay a motion at fixed simulation steps.
The [120 Hz worker](../docs/BENCHMARKS.md) advances the simulation separately from the browser's paint loop.
Fine simulation uses 48 samples around and a 6.5 mm row pitch.
The lighter option uses 32 and 9 mm. Grip and resolution changes refit the specimen. Force applies on press.

**Both legs** mirrors the next fitted sample motion, including Hard pull. Interactive
pointer grabs still select one side. Select **Fine simulation** for the dense grid.
The measured tick rate updates during motion.

## Fitted specimens

This optional mode takes your own trusted data. Keep inputs in the ignored local folder.
The output contains the supplied geometry and materials. Share it only with permission to redistribute them.
The build remaps local Rust source paths in both the scalar and SIMD modules.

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

### Packed materials and web build

The optional packer combines the seven sampled channels into two lossless WebP maps per style.
It verifies the decoded samples against the source before writing each map. Keep the manifest
local because it references the original surface files. From the repository root in PowerShell.

```powershell
npm install --prefix target/packer --no-save sharp@0.34.5
$env:NODE_PATH=(Resolve-Path target/packer/node_modules).Path
node preview/pack.mjs local/swatches.json target/materials
python preview/build.py --pair local/left.bin local/right.bin --swatches target/materials/packed.json
python preview/build.py --pair local/left.bin local/right.bin --swatches target/materials/packed.json --web --poster local/stockings.png
python -m http.server 8000 --bind 127.0.0.1 --directory target/Knit-Studio
```

The first page runs offline. The web directory loads each style's maps on selection over HTTP.
Both pages embed the fitted geometry. Only distribute builds whose meshes, materials and poster
are cleared for that use. Keep the source inputs and generated outputs outside Git.

Packaging splits coarse triangles along matching fixed trim boundaries and preserves UV wraps.
Below the ankle, the support follows the surface normals to keep the sole under the knit.

### Surface bindings

Each surface starts with two unsigned 32-bit counts for render vertices and triangles, followed by
these contiguous little-endian arrays in order.

1. Rest positions as three floats per render vertex in the same space as the simulation.
2. Material UVs as two floats per render vertex with V starting at the top.
3. Render triangles as three unsigned 32-bit render indices per triangle.
4. One unsigned 32-bit simulation vertex per render vertex. UV splits share the same displacement.
   Use 0xffffffff for fixed trim. A triangle containing 0xfffffffe is visible only on the support.

The fitted pair uses `Garment::pinch_local` for ordinary drags. **Cuff pinch** lets the rest of the
opening respond through knit tension. **Cuff roll** uses `Garment::roll_cuff`. Use **Zoom cuff** and
watch the top trim turn under the next layer. To try it by hand, hold Alt as you grab the top rim,
drag down, then pause. The grabbed section turns first and neighbouring sections catch up.
Release to see the layers settle, then Alt-drag the wrapped band up to unwind. Watch the leg
silhouette just above the band. Pressure under the roll draws the support inward and displaces
a little tissue alongside it. The portable sleeve supports the same gesture. See the [photo comparison](../docs/DESIGN.md#rolling-an-opening).

The fitted view estimates opacity from
coverage, area change and viewing angle. Overlaps accumulate attenuation before shading the nearest
surface. This approximates the inner layers with a darker thread color. Fine mode adds filtered shadows
from a single light. Each style can select a mechanical preset via `knit` (stocking, lace, sheer or fishnet).
Changing style, grip or resolution resets the pair. Replaying a motion reuses its fitted geometry.
Slip is cumulative travel under the finger weighted by the load at each contact. It can exceed net
displacement if the hand changes direction. The browser decodes a set on selection, so a high-resolution set may
briefly pause the view. The offline page embeds the maps. A web build loads them alongside the HTML.

## Frame measurements

The optional browser benchmark needs installed Chrome and Node with playwright-core available.
For an isolated install, run the following in PowerShell from the repository root.

```powershell
npm install --prefix target/browser playwright-core
$env:NODE_PATH=(Resolve-Path target/browser/node_modules).Path
node preview/profile.cjs target/Tactile-local.html
```

For the paired Fine workload run
`node preview/profile.cjs target/Tactile-local.html 0 roll,hard --both --fine`.
Optionally add `--load=N` for 1–64 full-screen draws per competing frame.
Record the reported time and cadence. Costs vary across devices.

Append a zero-based style index to profile a different material. The benchmark opens the packaged file
at 1250 by 940 CSS pixels. Optionally append a comma-separated selection such as `roll,hard,edge`.
One warm-up and two recorded trials per action cover ticks 3 through 90 of the drag. The number of
displayed poses varies with refresh and load. Reset is excluded. Solve and map report the
slower piece for each phase. Map includes preparing normal, area and topology data. Work
measures the whole batch on the clock worker, including communication and catch-up ticks. CPU covers the main animation callback,
including buffer uploads and draw submission. Age is time from publication to main-thread collection.
GPU uses elapsed queries over draw passes where supported. These costs overlap. The final triples
give estimated physics and draw rates for each trial, then missed clock intervals.
See [performance notes](../docs/BENCHMARKS.md) for the current results.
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
force slider applies to your grabs. Cuff roll uses the local rolling guide and leaves fracture disabled for that motion.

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

See the [earlier fitted lab measurements](../docs/BENCHMARKS.md#earlier-fitted-lab-measurements)
for the cost of splitting the knit and updating the mesh.
