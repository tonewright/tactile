# Contributing to Tactile

Start with the [repository guide](CLAUDE.md) and [design](docs/DESIGN.md). Install Git and Rust through
rustup. The repository pins Rust 1.95.0. All tests use generated data. The lab also needs Python 3 and
the WebAssembly target. The JavaScript checks run with Node.js 22.

For a fit or motion problem, include the revision, Rust version, platform, units, resolution, grip
settings, tick count and motion. For the lab, add the browser and GPU. Compare solver changes on the
same generated input and report timing and motion differences.

## Checks

During development, run the tests for the crate you changed, for example `cargo test --locked -p tactile-fabric`.
Before submitting a change, run the workspace checks from the repository root.

```sh
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
cargo doc --locked --workspace --no-deps
python tools/check_public.py
cargo deny --locked check
```

Install [cargo-deny](https://github.com/EmbarkStudios/cargo-deny) separately for the last check.
The [workflow](.github/workflows/check.yml) also treats documentation warnings as errors.
The public file check reads the Git index. Stage the files you intend to contribute first.
Review the staged diff for identifying data and material you cannot redistribute. The index check
accepts source, documentation and the HTML template. Keep binary assets in reviewed releases.
Review past commits separately.

## Lab checks

Run these for solver, binding or viewer changes. Replace `python` with `python3` as needed.

```sh
rustup target add wasm32-unknown-unknown --toolchain 1.95.0
python preview/build.py --scalar
python -c "import shutil; shutil.copyfile('target/Tactile.html', 'target/Tactile-scalar.html')"
python preview/build.py
python preview/check_trim.py
node preview/check-surface.mjs
node preview/check-worker.mjs
node preview/check.mjs target/Tactile.html target/Tactile-scalar.html
```

Open `target/Tactile.html` offline. Try **Side pull**, **Cuff roll** and **Stretch**. Check release,
reset and a second grab. The fitted view is optional. Its HTML embeds the inputs you supply.

## Performance and behaviour

Use the [benchmarks](docs/BENCHMARKS.md) for a change that touches fitting, simulation, mapping or
rendering. Compare the same motion and resolution on both revisions. Include the CPU, operating system,
build, thread count and browser or GPU where applicable. Report median and p95, missed ticks and any
visible difference. Include a small generated regression case for a bug fix.

## Pull requests

Explain the user-visible change, trade-offs and checks you ran. Update the matching guide and
[changelog](CHANGELOG.md) for API or behaviour changes. Add source credits to [NOTICES](NOTICES.md).
Use a short commit subject such as `fix(fabric): release a stationary pinch`.

Use synthetic fixtures you can redistribute. Keep fitted inputs, textures, private screenshots and
generated bundles out of Git and out of issues. For a sensitive report, see [Security](SECURITY.md).
Participation follows the [code of conduct](https://github.com/tonewright/.github/blob/main/CODE_OF_CONDUCT.md).
