# Knit lab

`python preview/build.py` embeds the release Wasm module and WebGL 2 view in one HTML file.
There is no server, runtime package install or network request. The generated synthetic example is
suitable for regression tests. Use Side pull and Cuff roll to replay a motion at fixed simulation steps.
At low frame rates the replay slows down. Fine simulation uses 48 samples around and a 6.5 mm row pitch.
The lighter option uses 32 and 9 mm. Grip and resolution changes refit the specimen. Force applies on press.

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

The native example discards a warm-up trial, checks finite mapped positions and times five runs of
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

Append a zero-based style index to profile a different material. The benchmark opens the packaged file
at 1250 by 940 CSS pixels. It replays local cuff, side and full roll actions in both modes. One warm-up
and two recorded trials per case give 88 moving frames after dropping the first frame of each trial.
It excludes reset time. CPU covers the animation callback including physics, mapping, normal updates and
submission. GPU uses elapsed queries over the draw passes where supported. The two can overlap.
Intervals are browser animation timestamps between rendered frames. These include the refresh cadence.
They do not measure display latency. Record the browser, graphics adapter, CPU, refresh rate and load.

## Trying a run on the fitted pair

With authored UVs supplied by `--swatches`, choose **Sample tear** to zoom to a run or choose
**Tear** and tap the fabric. Drag up to 80 mm from the initial press to widen the hole and
extend its ladders through five further stages. The lab uses a distance gesture for
repeatability. The trigger does not measure stress. **Grab** stretches the marked fabric.
**Clear** repairs it in place. Reset pair and changing material remove marks. Replays, grip
changes and resolution changes preserve them.

Opening the tool starts a worker from the inline page. The worker solves the rest directions
once per side and returns changed pixel rectangles. It serializes edits and clears. Old replies
are ignored after reset. The display uploads patches and refreshes mipmaps once per dirty
leg per draw. Hover over the tear count to see the last worker time and transfer size.
Only the supplied fitted surface has an authored UV atlas. The synthetic sleeve and pairs
without swatches retain their motion controls.
