# Integrating Tactile

A consumer can start with measured rings and omit the rig and band path entirely. Convert lengths to metres
once. Supply finite rest positions, indexed triangles, fitted rings ordered from the opening down and a unit
gravity direction. See [the sleeve constructor](../crates/lab/src/lib.rs). Retain one garment per piece.

The following examples use three crates. Add the ones you need to your Cargo manifest.
Keep them on the same Git revision, as described in the [installation guide](../README.md#install).

```toml
[dependencies]
tactile-fabric = { git = "https://github.com/tonewright/tactile", tag = "v0.1.0" }
tactile-touch = { git = "https://github.com/tonewright/tactile", tag = "v0.1.0" }
tactile-tear = { git = "https://github.com/tonewright/tactile", tag = "v0.1.0" }
```

The [support estimator](#estimating-support) and [prescribed travel](#prescribed-travel)
require a revision newer than v0.1.0 that exports `Upright` and `WearFit`. For these APIs,
replace each `tag` with `rev` and the same full commit ID from that revision.

## Estimating support

For weighted garments, a revision that exports `tactile_pull::garment_samples` lets you
check the cost before preparing skin weights. Pass the validated positions, triangles
and units per metre you will give to `find`, followed by your maximum sample count.
The function returns the count up to and including that maximum. It returns `None`
as soon as the next triangle would exceed the limit. The count covers the whole
garment before side selection and clipping. Budget separate support surfaces independently.

For one upright garment without measured rings, pass Z-up rest points in metres to
`Upright::measure`. This checks a height of 50–1500 mm and a width and depth no larger
than that height. Use `top()` for the first highest vertex. Call `limb(faces)` before
offering a free grab. It requires the same closed sections as `WearFit` and checks
index bounds and the cut budget. The estimate samples 25 levels, including the ends.
At each level it takes points within one level spacing and uses the smaller horizontal
radius, at least 3 mm, to seed 16 directions. The original triangles refine the support.
Rebuild after a rest shape edit. This fallback does not measure skin clearance.

## Grab and release

```rust
use tactile_fabric::{Garment, LIVE};
use tactile_touch::{PINCH, PINCH_REACH};

fn pull(g: &mut Garment, vertex: usize, mut travel: f32) -> f32 {
    if g.pinch(vertex, PINCH, PINCH_REACH) {
        for _ in 0..30 {
            g.drag([0.001, 0.0, 0.0]); // displacement since the last step, in metres
            g.step(travel, 1.0 / 60.0, LIVE);
        }
        travel = g.let_go().unwrap_or(travel);
        g.step(travel, 1.0 / 60.0, LIVE);
    }
    travel
}
```

For a local pinch, call `pinch_local` in place of `pinch`. At an opening this lets the untouched side
move under tension. The original `pinch` gathers the whole opening when a hold includes the rim.
For an outward turn use `roll_cuff(vertex, force, reach)` or the native worker’s `Action::Roll`.
Start at the opening or pick the outside of an existing roll. Drag down the limb to wind or
back up to unwind. Neighbouring sectors follow through tension and friction. On release the
guide switches off and `let_go` returns the travel at the grip.

Keep stepping with the returned edge travel while `moving() > 0`. Consume `lies()` after the step on each
displayed frame. Wake on new input even when the last step slept. Each contact can slip independently as the load grows.
Read cumulative slip with `Garment::slip()` before release. `LACE`, `SHEER` and `FISHNET` supply
different effective properties for experiments. They have not been calibrated to physical samples.
A host owns picking, frame scheduling, bindings and persistence. It must clear a held point when the surface identity changes.

## Compress the support under a roll

Call `garment.set_compression(true)` before rolling if the host can move its underlying mesh.
The default is rigid. Before moving the garment to a worker, cache `(turn, down, normal)`
from `garment.support_location(rest_point)` for each supporting vertex in limb space.
On each new pose, evaluate `Indent::at(&pose.compression, turn, down)` and subtract that
signed distance times the outward normal from the rest point. Direct callers use
`garment.compression()`. An empty profile restores the rest surface. Recompute shading
normals where appropriate. The portable and fitted previews both enable this response.

## Share the frame with a game

The lab and the native worker use `Garment::tick(travel)`. It advances **one fixed 1/120 s tick**.
At 60 Hz feed two successive inputs and map once. At 120 Hz feed one. Divide a frame's drag
across the ticks it covers. Repeating the entire displacement doubles the pull speed.
The configurable `step` interface above remains available. Keep one timing convention per hold.

On native targets, [worker::Worker](../crates/fabric/src/worker.rs) takes freshly fitted garments and
processes independent garments on at most two threads. Use one worker for the set. For a strict
one-thread budget choose `Worker::serial`. The host owns the clock and should
retain the most recent display buffers per piece. Poll once per frame. Submit up to two ticks per
piece when capacity is available. If busy, keep the last pose, retain button transitions and combine
pending drag. Omit idle pieces. A completed pose includes its matching topology. Release and repair
are explicit actions. Drop the worker off the render path before unloading the host. A host that
already schedules jobs can call `tick` and `lies_serial` on its own worker without starting another.

See [the paced native example](../crates/lab/examples/budget.rs) and [the frame budget measurements](BENCHMARKS.md).
A 120 Hz game has 8.33 ms for all work. Check render-thread cost, worker occupancy and GPU contention
independently in the target game. Light is the default for fitted pairs.

In the optional fitted preview, choose **Both legs** to exercise two fitted pieces with the same motion and see their combined cost.

## Pull until the knit breaks

Opt in on a detailed garment before its first local pinch. The default thresholds are experimental.
The band chain and ordinary cuff rolls do not fracture.

```rust
use tactile_fabric::{Fracture, Garment, LIVE};

fn hard_pull(g: &mut Garment, vertex: usize) {
    assert!(g.enable_fracture(Fracture::default()));
    assert!(g.pinch_local(vertex, 25., 0.015));
    let mut seen = 0;
    for _ in 0..45 {
        g.drag([0.00165, 0., 0.]);
        g.step(0., 1. / 60., LIVE);
        for split in &g.splits()[seen..] {
            // Update triangles spanning split.banks[0] and split.banks[1].
            // split.rest is the anchor for an optional visual run.
            println!("Split at {:?}", split.rest);
        }
        seen = g.splits().len();
    }
    let travel = g.let_go().unwrap();
    g.step(travel, 1. / 60., LIVE);
}
```

Local tensile energy accumulates independently around and along the tube. A grip can slip before the
fabric breaks. Each split creates two independently moving points. `opening(i)` measures their separation
in metres. Keep stepping after release until the cloth sleeps. `again()` repairs all splits and resets
the pose. Restore your original indices and reset the event cursor then. Each bank lists indices into
the original vertex array, so all render copies sharing an attachment must follow it. A sparse mesh can
have an empty bank and may need subdivision to display the cut. See [the fitted renderer](../preview/pair.js)
and [the mechanical limits](DESIGN.md).

## Draw holes and runs

Supply the triangles and UVs actually used by the renderer. Use one map per independently damageable
piece if their UVs overlap. `Rest` gives the up direction and units per metre. Anchor points use those
same rest units. Sizes and thread spacing are millimetres. A caller can use the authored
`tactile_tear::field` path to generate a complete mipmapped RGBA8 field for several sets at once.
For interactive edits, retain one `Damage` per piece.

```rust
use tactile_tear::{Damage, Pieces, Rest, Tear, Region};

fn snag(mesh: Pieces<'_>, at: [f32; 3]) -> Option<(Damage, Region)> {
    let mut surface = Damage::new(mesh, Rest { up: [0., 0., 1.], per_metre: 1. })?;
    let patch = surface.add(Tear { at: Some(at), hole: 9., up: 22., down: 48.,
                                   ..Default::default() })?;
    Some((surface, patch))
}
```

Initialize a square linear texture of `surface.side()` texels per edge with `UNTOUCHED`.
Apply each returned region to level zero at its origin, then filter the mip chain once per displayed
update. Keep the unfiltered base level for small openings. Clear both the surface and its texture to
repair. The [lab shader](../preview/render.js) draws the surviving threads. A texture mark alone leaves
the load path intact. The fitted lab also uses marks for laddering near physical splits.

## Prescribed travel

Use `WearFit::new` with the original triangle indices and Z-up rest positions in metres.
The binding samples the authored shell at horizontal cuts. It needs one tube, an upper
opening and enough closed sections down the limb. Bind again after a rest shape changes.

Call `fit.bind_body(points, faces)` for each candidate body in the same rest pose
before binding trim or creating a motion. A shared fit returns `WearError::InUse`
until you drop the trim and motion. An exclusive fit returns false for insufficient
coverage and rejects a second match with `WearError::Ambiguous`.
Check `has_body()` if measured support is required.
Uncovered sections use the fitted shell. A sampled surface cannot guarantee triangle
clearance. Rebuild the binding when the body, garment shape or visibility changes.

Use `fit.trim(points)` for sewn details or `fit.trim_mesh(points, faces)` for a
decoration that may have two hanging ends. Only pass explicitly associated details.
An unsupported span or a distant detail returns `WearError::Detached`.

Check `accepts_knit(travel, knit)` before committing a distance. For a reproducible
held pose, `pose` replays a pull from rest at up to 0.36 m/s and holds for 100 ms.
To release that same pose, obtain `fit.held(travel, knit)` and tick it with `None`.
For interactive use, create `fit.motion(knit, maximum_travel)` once. Advance one
120 Hz tick per `tick(Some(distance))` using absolute metres. Continue with
`tick(None)` after release. Sample the garment and trim from that same clock and
publish them together. Sampling does not advance time. Use `Garment` for a local
pinch, rolling the opening over itself or tearing the knit.
