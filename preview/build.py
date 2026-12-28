"""Build the standalone lab or the fitted web demo."""
import argparse
import base64
import json
import os
from pathlib import Path
import shutil
import subprocess
from trim import stitch


def encode(path):
    return base64.b64encode(path.read_bytes()).decode("ascii")


def swatches(path, external):
    config = json.loads(path.read_text(encoding="utf-8"))
    a, b = config["surfaces"]
    fabrics = []
    for index, item in enumerate(config["materials"]):
        if config.get("packed"):
            names = item["maps"]
            if names != [f"yarn-{index}.webp", f"knit-{index}.webp"]:
                raise ValueError("Expected the ordered yarn and knit maps from pack.mjs")
            maps = names if external else [encode(path.parent / name) for name in names]
        else:
            if external:
                raise ValueError("External materials require packed maps")
            maps = [encode(path.parent / item[k]) for k in ("thread", "coverage", "relief")]
        profile = ["stocking", "lace", "sheer", "fishnet"].index(item.get("knit", "stocking"))
        fabrics.append({"name": item["name"], "maps": maps, "knit": profile})
    if not fabrics:
        raise ValueError("Provide at least one material")
    surfaces = [base64.b64encode(stitch((path.parent / name).read_bytes())).decode("ascii") for name in (a, b)]
    return {"surfaces": surfaces, "fabrics": fabrics, "packed": bool(config.get("packed")), "external": external}


cli = argparse.ArgumentParser()
cli.add_argument("--pair", nargs=2, type=Path, help="Local fitted left and right specimens")
cli.add_argument("--scalar", action="store_true", help="Build for Wasm engines without SIMD")
cli.add_argument("--swatches", type=Path, help="Local surface bindings and original or packed map sets for a fitted pair")
cli.add_argument("--web", action="store_true", help="Load packed maps on demand beside the fitted HTML")
cli.add_argument("--poster", type=Path, help="PNG preview for the web build")
args = cli.parse_args()
if args.poster and not args.web:
    cli.error("--poster requires --web")
if args.web:
    if args.poster:
        args.poster = args.poster.resolve()
    if args.swatches:
        args.swatches = args.swatches.resolve()
if args.web and not args.swatches:
    cli.error("--web requires --swatches with packed maps")
if args.swatches and not args.pair:
    cli.error("--swatches requires --pair")
parts = [encode(path) for path in args.pair or []]
bundle = swatches(args.swatches, args.web) if args.swatches else None
here = Path(__file__).resolve().parent
os.chdir(here.parent)
target = Path(os.environ.get("CARGO_TARGET_DIR", "target"))
# Rust panic locations can embed the build machine's home directory in the distributed page.
build_env = os.environ.copy()
encoded = "CARGO_ENCODED_RUSTFLAGS"
target_flags = "CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUSTFLAGS"
if encoded in build_env:
    flags = list(filter(None, build_env[encoded].split("\x1f")))
else:
    flags = build_env.get("RUSTFLAGS", build_env.get(target_flags, "")).split()
feature = "-simd128" if args.scalar else "+simd128"
flags.extend(["-C", f"target-feature={feature}"])
cargo_home = build_env.get("CARGO_HOME") or str(Path.home() / ".cargo")
prefixes = {}
for root, label in [(str(here.parent), "tactile"), (cargo_home, "cargo")]:
    path = Path(root)
    for prefix in (root, str(path.absolute()), str(path.resolve())):
        if Path(prefix).is_absolute():
            prefixes[prefix] = label
flags.extend(f"--remap-path-prefix={prefix}={label}" for prefix, label in prefixes.items())
build_env[encoded] = "\x1f".join(flags)
subprocess.run(["cargo", "build", "--locked", "--release", "--target",
                "wasm32-unknown-unknown", "-p", "tactile-lab"], check=True, env=build_env)
binary = target / "wasm32-unknown-unknown/release/tactile_lab.wasm"
wasm = binary.read_bytes()
if any(prefix.encode("utf-8") in wasm for prefix in prefixes):
    raise RuntimeError("The Wasm module still contains a local build path")
html = (here / "lab.html").read_text(encoding="utf-8")
runtime = ["motion.js"] + (["mesh.js"] if parts else [])
html = html.replace("{{runtime}}", "\n".join((here / script).read_text(encoding="utf-8") for script in runtime))
styles = ("bed", "button", "field", "slider", "switch", "chip")
html = html.replace("{{controls.css}}", "\n".join(
    (here / "lumen" / (name + ".css")).read_text(encoding="utf-8") for name in styles))
for name in ("lumen.css", "style.css", "controls.js", "lab.js", "render.js"):
    source = "pair.js" if parts and name == "lab.js" else name
    html = html.replace("{{" + name + "}}", (here / source).read_text(encoding="utf-8"))
if parts:
    html = html.replace('<section id="stage">', '<section id="stage"><div id="loading" role="status">Preparing the pair…</div>')
    html = html.replace('type="checkbox" checked', 'type="checkbox"')
    html = html.replace("Interactive knit sleeve", "Interactive fitted stockings")
    html = html.replace("Knit sleeve", "Stockings").replace("Reset sleeve", "Reset pair").replace("the sleeve.", "the pair.")
    html = html.replace("01 &nbsp; / &nbsp; NYLON BLEND", "02 &nbsp; / &nbsp; FITTED PAIR")
    html = html.replace("Alt-drag the rim to roll · Pull a side outward", "Alt-drag the rim to roll · Scroll to zoom · Right-drag to rotate")
    html = html.replace('id="edge">Cuff roll</button></div>',
                        'id="edge">Cuff pinch</button></div><div class="pair actions">'
                        '<button id="roll">Cuff roll</button><button id="focus">Zoom cuff</button></div>')
    html = html.replace('<div class="readout">', '<div class="readout"><div><span>Slip</span><b id="slip">0 mm</b></div>')
    html = html.replace("Grip and resolution changes reset the pair.", "Style, grip and resolution reset the pair.")
    if bundle:
        html = html.replace('id="forceValue">10 N', 'id="forceValue">15 N').replace('max="40" step="1" value="10"', 'max="40" step="1" value="15"')
        html = html.replace('<label class="toggle"><input id="fine"', '<div class="switches"><label class="toggle"><input id="fine"').replace(
            'Fine simulation</label>', 'Fine simulation</label><label class="toggle"><input id="rip" type="checkbox" checked> Pull to rip</label></div>')
        html = html.replace("Style, grip and resolution reset the pair.", "Style, grip and solver settings reset the pair.")
        html = html.replace("<aside>", '<aside class="collection">').replace(
            "<h2>Sample motion</h2>",
            '<div class="swatch"><label for="fabric">Stocking style</label><button id="turn">Turn 180°</button></div><select id="fabric"></select>'
            '<h2>Sample motion</h2>')
        html = html.replace(">Nylon</button>", ">Fabric</button>")
        html = html.replace("<h2>Sample motion</h2>",
            '<div class="tools pair"><button id="grab" aria-pressed="true">Grab</button>'
            '<button id="tear" aria-pressed="false">Tear</button></div>'
            '<div class="tearActions"><button id="hard">Hard pull · 25 N</button><button id="snag">Snag</button>'
            '<output id="damage" aria-live="polite">0 tears</output><button id="mend">Clear</button></div>'
            '<h2>Sample motion</h2>')
        html = html.replace("Pinch the top edge to gather the cuff. Pull the fabric below it to stretch a patch, then release.",
                            "Grab and pull firmly to rip the knit. Increase pinch force if it slips. Tear draws a snag.")
        html = html.replace("<script>const binary=", "<script>" + (here / "tears.js").read_text(encoding="utf-8") +
                            "</script><script>const binary=")
    html = html.replace("<h2>Sample motion</h2>", '<div class="switches"><h2>Sample motion</h2>'
                        '<label class="toggle"><input id="both" type="checkbox"> Both legs</label></div>')
    html = html.replace('<aside', '<aside inert')
    # Put data in its own script. Treat local names as text even if they contain end tags.
    payload = "const fitted=" + json.dumps(parts) + ",bundle=" + json.dumps(bundle).replace("<", "\\u003c") + ";"
    html = html.replace("<script>const binary=", "<script>" + payload + "</script><script>const binary=")
out = target / ("Tactile-local.html" if parts else "Tactile.html")
if args.web:
    out = target / "Knit-Studio" / "index.html"
    out.parent.mkdir(exist_ok=True)
    for fabric in bundle["fabrics"]:
        for name in fabric["maps"]:
            shutil.copyfile(args.swatches.parent / name, out.parent / name)
    if args.poster:
        shutil.copyfile(args.poster, out.parent / "stockings.png")
out.write_text(html.replace("{{wasm}}", base64.b64encode(wasm).decode("ascii")), encoding="utf-8", newline="\n")
print(out.resolve())
