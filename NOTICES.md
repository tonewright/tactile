# Notices

Tactile is licensed under [GPL-3.0-or-later](LICENSE). Copyright 2026 stringwright.
Individual source files retain their licence and copyright notices.

## Source history

The fitting, cut, band, pointer and fabric code originated in Overtone at
`2249de9e7248b72bdc17c29d3e87e8781e1b1e90` under GPL-3.0-or-later. The palette and release
behaviour also draw on `31ea48fda` and `f6ade0219`. The tear generator originated at `301b386e1`.
These identifiers record provenance. Building Tactile requires no Overtone checkout.

## Dependencies

[Contour](https://github.com/tonewright/contour) supplies vector operations, falloff curves and sparse
factorization under GPL-3.0-or-later. The workspace pins its Git revision in [Cargo.toml](Cargo.toml).

The [lockfile](Cargo.lock) also includes [Rayon](https://github.com/rayon-rs/rayon),
[Crossbeam](https://github.com/crossbeam-rs/crossbeam) and [Either](https://github.com/rayon-rs/either).
Their packages declare MIT or Apache-2.0. See the upstream projects for licence texts and notices.

The demo embeds the unmodified [Lumen control styles](preview/lumen) and [Lumen design tokens](https://github.com/tonewright/lumen/blob/0314bb44b8f84205d0acfbd8bfe041a4c8b885db/styles/tokens.css)
from v0.13.0, copyright 2026 stringwright, GPL-3.0-or-later.

## Examples and images

The [README](README.md) shows the fitted pair from the [Knit Studio release](https://github.com/tonewright/tactile/releases/tag/v0.1.0).
The release includes Tonewright's reconstructed leg surfaces, stocking designs and material
maps. These assets accompany the demo separately from the library source.

The default [offline build](preview/README.md) creates its [sleeve](crates/lab/src/lib.rs) in code.
The fixture crate also generates its own rigs and surfaces. The comparison photographs linked
from the [design notes](docs/DESIGN.md) remain on their respective sites.
