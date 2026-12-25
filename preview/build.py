"""Build the portable lab. Only Python, Cargo and Rust's wasm target are needed."""
import base64
import os
import argparse
import json
from pathlib import Path
import subprocess

cli = argparse.ArgumentParser()
cli.add_argument("--pair", nargs=2, type=Path, help="Local fitted left and right specimens")
args = cli.parse_args()
parts = [base64.b64encode(path.read_bytes()).decode() for path in args.pair or []]
here = Path(__file__).resolve().parent
os.chdir(here.parent)
target = Path(os.environ.get("CARGO_TARGET_DIR", "target"))
subprocess.run(["cargo", "build", "--locked", "--release", "--target",
                "wasm32-unknown-unknown", "-p", "tactile-lab"], check=True)
binary = (target / "wasm32-unknown-unknown/release/tactile_lab.wasm").read_bytes()
html = (here / "lab.html").read_text(encoding="utf-8")
for name in ("style.css", "lab.js", "render.js"):
    source = "pair.js" if parts and name == "lab.js" else name
    html = html.replace("{{" + name + "}}", (here / source).read_text(encoding="utf-8"))
if parts:
    html = html.replace('type="checkbox" checked','type="checkbox"')
    html = html.replace("Interactive knit sleeve", "Interactive fitted stockings")
    html = html.replace("Knit sleeve", "Stockings").replace("Reset sleeve", "Reset pair").replace("the sleeve.", "the pair.")
    html = html.replace("01 &nbsp; / &nbsp; NYLON BLEND","02 &nbsp; / &nbsp; FITTED PAIR")
    html = html.replace("Drag the cuff down or pull a side outward", "Pull a side · Scroll to zoom · Right-drag to rotate")
    html = html.replace("<script>const binary=", "<script>const fitted=" + json.dumps(parts) + ";</script><script>const binary=")
out = target / ("Tactile-local.html" if parts else "Tactile.html")
out.write_text(html.replace("{{wasm}}", base64.b64encode(binary).decode()), encoding="utf-8")
print(out.resolve())
