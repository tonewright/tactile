"""Build the portable lab. Only Python, Cargo and Rust's wasm target are needed."""
import argparse
import base64
import json
import os
from pathlib import Path
import subprocess


def encode(path):
    return base64.b64encode(path.read_bytes()).decode("ascii")


def swatches(path):
    config = json.loads(path.read_text(encoding="utf-8"))
    a, b = config["surfaces"]
    fabrics = []
    for item in config["materials"]:
        maps = [encode(path.parent / item[k]) for k in ("thread", "coverage", "relief")]
        profile = ["stocking", "lace", "sheer", "fishnet"].index(item.get("knit", "stocking"))
        fabrics.append({"name": item["name"], "maps": maps, "knit": profile})
    if not fabrics:
        raise ValueError("Provide at least one material")
    return {"surfaces": [encode(path.parent / name) for name in (a, b)], "fabrics": fabrics}


cli = argparse.ArgumentParser()
cli.add_argument("--pair", nargs=2, type=Path, help="Local fitted left and right specimens")
cli.add_argument("--gpu", action="store_true", help="Start with the WebGPU solver, Fine and paired sample motions")
cli.add_argument("--scalar", action="store_true", help="Build for Wasm engines without SIMD")
cli.add_argument("--swatches", type=Path, help="Local surface bindings and PNG map sets for a fitted pair")
args = cli.parse_args()
if args.swatches and not args.pair:
    cli.error("--swatches requires --pair")
parts = [encode(path) for path in args.pair or []]
bundle = swatches(args.swatches) if args.swatches else None
here = Path(__file__).resolve().parent
os.chdir(here.parent)
target = Path(os.environ.get("CARGO_TARGET_DIR", "target"))
# Set the feature only for the lab target, leaving other Cargo consumers alone.
build_env = os.environ.copy()
flags = "CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUSTFLAGS"
feature = "-simd128" if args.scalar else "+simd128"
if "CARGO_ENCODED_RUSTFLAGS" in build_env:
    flags = "CARGO_ENCODED_RUSTFLAGS"
    sep = "\x1f"
else:
    if "RUSTFLAGS" in build_env:
        flags = "RUSTFLAGS"
    sep = " "
build_env[flags] = sep.join(filter(None, (build_env.get(flags), "-C", f"target-feature={feature}")))
subprocess.run(["cargo", "build", "--locked", "--release", "--target",
                "wasm32-unknown-unknown", "-p", "tactile-lab"], check=True, env=build_env)
binary = target / "wasm32-unknown-unknown/release/tactile_lab.wasm"
html = (here / "lab.html").read_text(encoding="utf-8")
shader = json.dumps((here / "solve.wgsl").read_text(encoding="utf-8"))
html = html.replace("{{runtime}}", "const computeSource=" + shader + ";\n{{runtime}}")
runtime = ["compute.js", "motion.js"] + (["mesh.js"] if parts else [])
html = html.replace("{{runtime}}", "\n".join((here / script).read_text(encoding="utf-8") for script in runtime))
for name in ("style.css", "lab.js", "render.js"):
    source = "pair.js" if parts and name == "lab.js" else name
    html = html.replace("{{" + name + "}}", (here / source).read_text(encoding="utf-8"))
if parts:
    html = html.replace('type="checkbox" checked', 'type="checkbox"')
    html = html.replace("Interactive knit sleeve", "Interactive fitted stockings")
    html = html.replace("Knit sleeve", "Stockings").replace("Reset sleeve", "Reset pair").replace("the sleeve.", "the pair.")
    html = html.replace("01 &nbsp; / &nbsp; NYLON BLEND", "02 &nbsp; / &nbsp; FITTED PAIR")
    html = html.replace("Drag the cuff down or pull a side outward", "Pull a side · Scroll to zoom · Right-drag to rotate")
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
    # Put data in its own script. Treat local names as text even if they contain end tags.
    payload = "const fitted=" + json.dumps(parts) + ",bundle=" + json.dumps(bundle).replace("<", "\\u003c") + ";"
    html = html.replace("<script>const binary=", "<script>" + payload + "</script><script>const binary=")
if args.gpu:
    for key in ("compute", "fine", "both"):
        html = html.replace(f'id="{key}" type="checkbox">', f'id="{key}" type="checkbox" checked>')
out = target / ("Tactile-GPU.html" if args.gpu else "Tactile-local.html" if parts else "Tactile.html")
out.write_text(html.replace("{{wasm}}", encode(binary)), encoding="utf-8")
print(out.resolve())
