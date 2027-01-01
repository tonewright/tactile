# Changelog

## Unreleased

- Count garment section samples with `tactile_pull::garment_samples` before allocating a fit.
- Estimate a support for a Z-up garment without a measured body using `Upright`.
- Report `WearError::InUse` when binding a body after trim or motion shares the fit.
- Fit a measured cuff position and its linked trim to an upright garment with `WearFit`.
  Preserve the opening, transport surface frames and keep the lower end anchored.
- Bind a separate contact surface and drive the whole opening at 120 Hz with
  `WearMotion`. Sample held, released and attached surfaces on one clock.

## 0.1.0

- Fit a tubular mesh to a limb from skin weights and sample the opening and cross sections.
- Drive bone bands or simulate a detailed knit with sliding grips, self-contact and sleeping.
- Roll a cuff from a local grip, unwind it and optionally sample pressure on the supporting surface.
- Split the knit under sustained tension and report both banks of a break. Generate visual holes
  and runs separately on a rest surface.
- Advance at 120 Hz on a bounded native worker or in the offline WebAssembly lab. Compare scalar
  and SIMD builds on a generated sleeve.
- Use Lumen controls in Knit Studio, join fixed ankle trim and inset the sole support. Optionally
  pack fitted materials losslessly and load each style on demand in a web build.
- Build from public dependencies with the pinned Rust toolchain.
