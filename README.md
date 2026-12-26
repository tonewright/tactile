# Tactile

Tactile fits a piece of fabric to a limb and simulates what happens when you take hold of it. It exposes
numeric Rust APIs for authoring tools, games and offline processing. The first supported shape is a fitted
tube with an opening, such as a stocking or sleeve. Materials, host graphics and file formats are independent.

## Try it

Use the pinned Rust toolchain, Python 3 and Git read access to [Contour](https://github.com/tonewright/contour).

```sh
rustup target add wasm32-unknown-unknown --toolchain 1.95.0
python preview/build.py
```

Open `target/Tactile.html` in a WebGL 2 browser with WebAssembly SIMD. For older engines build with
`python preview/build.py --scalar`. Both versions work offline.

Grab the edge to gather the cuff, or pull outward near a silhouette and let go.
Compare the same motion with different grip and pressure. **Stretch**
shows local area change. **Solver** measures the WebAssembly step alone. The readout retains the last
active frame while the simulation sleeps.

The [lab](preview/README.md) runs the same Rust knit implementation as a native caller. It includes a
synthetic specimen, a local-only fitted mesh option and a [native benchmark](crates/lab/examples/measure.rs).

## Integrate

| Crate | Input and output |
| --- | --- |
| [tactile-pull](crates/pull) | Finds a limb and opening from weighted geometry, exposes measured sections and fits bands to a slot budget. See the [synthetic rig example](crates/pull/tests/fitted.rs). |
| [tactile-cut](crates/cut) | Shares section and band data, including the cut digest. |
| [tactile-touch](crates/touch) | Projects a pointer displacement through a camera and defines the default pinch force and reach. |
| [tactile-chain](crates/chain) | Moves a small ordered set of bands along a limb with friction and recovery. Use when a host only poses bones. |
| [tactile-fabric](crates/fabric) | Simulates stretch, bend, grip and fold contact on a knit grid. Returns each input vertex's position and rotation and optional load-driven mesh splits. |
| [tactile-tear](crates/tear) | Places holes and runs on a rest mesh. Builds an authored mip chain or updates a persistent texture by rectangle. No motion solver required. |
| [union-find](crates/union-find) | Groups connected vertices with a stable representative. |

A consumer can start with measured rings and omit the rig and band path entirely. Convert lengths to metres
once. Supply finite rest positions, indexed triangles, fitted rings ordered from the opening down and a unit
gravity direction. See [the working constructor](crates/lab/src/lib.rs). Retain one garment per piece.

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
move under tension. The original `pinch` rolls the entire opening when a hold includes the rim.
Keep stepping with the returned edge travel while `moving() > 0`. Consume `lies()` after the step on each
displayed frame. Wake on new input even when the last step slept. The local grip yields contact by contact, switching from static friction to sliding friction as the
load grows. Read cumulative slip with `Garment::slip()` before release. `LACE`, `SHEER` and `FISHNET` supply
different effective properties for experiments. They have not been calibrated to physical samples.
A host owns picking, frame scheduling,
bindings and persistence. It must clear a held point when the surface identity changes.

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
have an empty bank and may need subdivision to display the cut. See [the fitted renderer](preview/pair.js)
and [the mechanical limits](DECISIONS.md).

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
repair. The [lab shader](preview/render.js) draws the surviving threads. A texture mark alone leaves
the load path intact. The fitted lab also uses marks for laddering near physical splits.

## Check a change

```sh
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
cargo doc --locked --workspace --no-deps
cargo run --release --locked -p tactile-lab --example measure
```

The pinned Contour revision supplies vector and lane operations, falloff curves and sparse factorization. No renderer is required by the
library. [Design and next steps](DECISIONS.md) cover the solver boundaries, performance and the work
remaining for fine sheer cloth and persistent tearing.

## Origin

Extracted under GPL-3.0-or-later from [Overtone at 2249de9e7](https://github.com/tonewright/overtone/tree/2249de9e7248b72bdc17c29d3e87e8781e1b1e90).
The palette and retained release work comes from Overtone commits `31ea48fda` and `f6ade0219`.
Historical references to FABRIC-FOLDS, PULLED-PIECES and TOUCHED-BY-POINTER in the sources refer to
that repository's docs. See [LICENSE](LICENSE).

The tear generator comes from Overtone at `301b386e1`. Its statement parser, job scheduling, field digest
and game shader remain in the host. The public surface API has no game or rendering dependency.
