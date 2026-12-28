# Reviewing a release

Tactile is distributed through Git. All workspace packages have registry publication disabled.

## Review the public contents

1. Review the tree and all refs intended for publication. Look at historical file names, commit
   messages, author addresses, large blobs, external links and the source credits in [NOTICES](NOTICES.md).
   Run `python tools/check_public.py` and inspect `git ls-files`. The check covers the current index only.
2. Review repository settings, collaborator access, automation grants, older workflow logs, caches,
   artifacts, releases, issues and attachments. Confirm the build works without private credentials.
   Check the private reporting route in [SECURITY](SECURITY.md).
3. From a clean checkout with an empty Cargo cache, run `cargo fetch --locked`, the
   [workspace and lab checks](CONTRIBUTING.md#checks) and the README example. Confirm the default
   lab runs offline and contains only generated inputs.
4. Review the contents of `git archive HEAD`. Keep local models, captures and build directories
   out of the source tree. Only bundle fitted meshes, materials and images cleared for distribution.
   Inspect the [web build](preview/README.md#packed-materials-and-web-build) and offline page for
   machine paths, embedded data, matching sources and dependency notices.

## For each release

- Update the workspace version, lockfile and [changelog](CHANGELOG.md). Document changes to public
  APIs, numerical tolerances, units, defaults, ordering and minimum Rust version.
- Compare affected [benchmarks](docs/BENCHMARKS.md) and verify the checks on the exact commit.
- After approval, tag the tested revision as `vX.Y.Z`. Verify a separate consumer can fetch the tag
  and run the [README](README.md#grab-a-patch) example. Update the installation example to the tag.
- Upload the reviewed HTML, web archive, poster and SHA-256 checksums as release assets.
  Verify anonymous downloads and check the README image and links against the published assets.
