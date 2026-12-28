# Working in Tactile

Read the [README](README.md), [design](docs/DESIGN.md) and [contribution guide](CONTRIBUTING.md).
Check the working tree before editing. Leave other people's changes intact.

## Where changes belong

- `crates/pull` fits a weighted mesh. `cut` defines the shared section and band data. Preserve ordering
  and digest stability when changing either side of the binding.
- `chain` moves bone bands. `fabric` owns the detailed knit, contact, grip, compression, fracture and
  native worker. `touch` projects pointer movement. `tear` generates visual damage on a rest surface.
  Keep these crates independent of renderers, game APIs and host file formats.
- `union-find` supplies deterministic connected sets. `fixtures` generates test geometry.
- `lab` binds the library to WebAssembly and contains native examples. The browser code and packager
  live in `preview/`. Keep the generated sleeve usable offline without fitted inputs.

## Invariants

Keep solver lengths in metres, times in seconds and forces in newtons. Document different boundary units.
Treat a drag as displacement since the preceding input. Check 60 and 120 Hz presentation at shared times.
Publish topology, pressure and vertex data together. Keep fitting and worker shutdown off the render path.
Preserve the scalar reference when changing SIMD kernels.

## Before handing off

Run the [checks](CONTRIBUTING.md#checks). For changes to the solver, bindings or viewer, rebuild both
portable labs and run the [lab checks](CONTRIBUTING.md#lab-checks). Benchmark hot paths on the same
hardware, motion, resolution and build. Report the comparison and any checks you could not run.

Use generated test fixtures. Keep fitted models, materials, captures and bundled local pages in `local/`
or `target/`. Review the staged paths and run `python tools/check_public.py`. Preserve licence notices and
source credits. Update the [documentation index](DECISIONS.md) when adding or moving a guide.
