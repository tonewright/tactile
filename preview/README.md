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
