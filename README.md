<h1 align="center">Tactile</h1>

<p align="center">Fit, grab, roll and tear knitted fabric in Rust.</p>

<p align="center">
  <a href="https://github.com/tonewright/tactile/actions/workflows/check.yml"><img src="https://github.com/tonewright/tactile/actions/workflows/check.yml/badge.svg?branch=main&amp;event=push" alt="Check Tactile"></a>
  <a href="Cargo.toml"><img src="https://img.shields.io/badge/Rust-1.95%2B-19705f?labelColor=161920" alt="Rust 1.95 or later"></a>
  <a href="preview/README.md"><img src="https://img.shields.io/badge/Knit%20Studio-WebAssembly-19705f?labelColor=161920" alt="Knit Studio for WebAssembly"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/licence-GPL--3.0--or--later-19705f?labelColor=161920" alt="GPL-3.0-or-later"></a>
</p>

<p align="center">
  <a href="#try-it">Try it</a> ·
  <a href="#install">Install</a> ·
  <a href="#grab-a-patch">Grab a patch</a> ·
  <a href="#performance">Performance</a> ·
  <a href="#crates">Crates</a> ·
  <a href="docs/DESIGN.md">Design</a>
</p>

Tactile simulates fabric fitted around a limb, such as a sleeve or stocking. Pull on one side of a cuff
and the rest follows as tension builds. A grip can slip, a released fold can settle against the skin,
and a hard pull can split the knit.

The library takes geometry and motion as numbers. Your application handles picking, drawing and storage.
The current solver supports tubes with an opening. Material presets and the pressure response are experimental.

[![Knit Studio with the fitted lace stockings](https://github.com/tonewright/tactile/releases/download/v0.1.0/stockings.png)](https://github.com/tonewright/tactile/releases/tag/v0.1.0)

## Try it

[Download Knit Studio](https://github.com/tonewright/tactile/releases/download/v0.1.0/Knit-Studio.html)
and open the saved HTML in a WebGL 2 browser. The demo runs offline with three stocking styles.
Try **Cuff roll**, then enable **Both legs** and **Fine simulation** and try **Hard pull**.
Use **Reset pair** to start again. The [release](https://github.com/tonewright/tactile/releases/tag/v0.1.0)
also includes a web build that loads the selected material on demand.

### Build the synthetic sleeve

With Rust installed through rustup, Python 3 and Git, build the [Knit Studio](preview/README.md) from the
repository root. The lab generates its own sleeve.

```sh
rustup target add wasm32-unknown-unknown --toolchain 1.95.0
python preview/build.py
```

Open `target/Tactile.html` in a WebGL 2 browser. Drag the side of the sleeve, or hold **Alt** and drag the
rim down to roll it. Drag back up to unwind. Switch to **Stretch** to see where the fabric changes area.
The page works offline. For browsers without WebAssembly SIMD, build with `python preview/build.py --scalar`.

## Install

Use Cargo with Rust 1.95 or later. The crates are distributed through Git. While the API is experimental,
use the same revision for every Tactile dependency and commit your application's lockfile.

```toml
[dependencies]
tactile-fabric = { git = "https://github.com/tonewright/tactile", tag = "v0.1.0" }
```

## Grab a patch

Start with a [fitted garment](crates/lab/src/lib.rs) and the vertex your application picked.
This example pulls it 1 mm along X on each of 30 ticks, then releases it.

```rust
use tactile_fabric::Garment;

fn tug(cloth: &mut Garment, vertex: usize, travel: f32) -> f32 {
    if !cloth.pinch_local(vertex, 10.0, 0.015) {
        return travel;
    }
    for _ in 0..30 {
        cloth.drag([0.001, 0.0, 0.0]);
        cloth.tick(travel);
    }
    let released = cloth.let_go().unwrap_or(travel);
    cloth.tick(released);
    released
}
```

Continue ticking with the returned opening position until `moving()` reaches zero. Read `lies()` once
per displayed pose. The [integration guide](docs/INTEGRATION.md) covers units, whole-opening grips,
support compression, worker scheduling and the topology changes a tear requires.

## Performance

The CPU solver advances in fixed 1/120 s ticks. A native worker can process two garments in parallel
and map the result once per displayed pose. At 60 frames per second, split the drag over two ticks.

Measure the generated sleeve on your machine, including how often the host has to reuse a pose.

```sh
cargo run --release --locked -p tactile-lab --example budget
```

The [benchmarks](docs/BENCHMARKS.md) separate solver time, mesh updates and frame intervals.
Start with Light for several pieces. Test Fine alongside your renderer before budgeting for 120 FPS.

## Crates

| Crate | Use it to |
| :--- | :--- |
| [`tactile-fabric`](crates/fabric) | Simulate folds, grip, rolling, local pressure and physical splits. |
| [`tactile-chain`](crates/chain) | Move bands along a limb when the host only poses bones. |
| [`tactile-pull`](crates/pull) | Find the limb and opening in a [weighted mesh](crates/pull/tests/fitted.rs) and fit bands. |
| [`tactile-cut`](crates/cut) | Share measured cross sections, band bindings and their digest. |
| [`tactile-touch`](crates/touch) | Project a pointer drag onto a surface or limb. |
| [`tactile-tear`](crates/tear) | Draw holes and runs in a texture independently of physical fracture. |
| [`union-find`](crates/union-find) | Group connected vertices under a stable representative. |

[`tactile-lab`](crates/lab) contains the browser bindings and native examples.
[`tactile-fixtures`](crates/fixtures) generates rigs and surfaces for tests.

## Project

[Documentation](DECISIONS.md) · [Changelog](CHANGELOG.md) · [Contributing](CONTRIBUTING.md) ·
[Code of conduct](https://github.com/tonewright/.github/blob/main/CODE_OF_CONDUCT.md) · [Security](SECURITY.md) · [Credits](NOTICES.md)

Licensed under [GPL-3.0-or-later](LICENSE).
