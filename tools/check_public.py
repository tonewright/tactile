"""Review the Git index for local lab data, binary assets and broken documentation links."""

import posixpath
import re
import subprocess
from pathlib import Path, PurePosixPath

ROOT = Path(__file__).resolve().parents[1]
TEXT = {".rs", ".toml", ".lock", ".py", ".js", ".cjs", ".mjs", ".css", ".md", ".yml"}
SPECIAL = {".gitattributes", ".gitignore", ".cargo/config.toml", ".github/CODEOWNERS",
           "LICENSE", "preview/lab.html"}
SCREENSHOT = "docs/knit-lab.png"
LOCAL_PATH = re.compile(r"(?i)(?:\b[A-Z]:[\\/]|/(?:Users|home)/[^/\s]+/)")
LINK = re.compile(r'\]\(([^)\s]+)\)|(?:href|src)="([^"]+)"')


def index():
    rows = subprocess.check_output(["git", "ls-files", "--stage", "-z"], cwd=ROOT)
    for row in rows.split(b"\0"):
        if row:
            fields, name = row.split(b"\t", 1)
            mode, oid, stage = fields.decode().split()
            yield name.decode(), mode, oid, stage


def inspect(name, data, paths):
    if name == SCREENSHOT:
        if not data.startswith(b"\x89PNG\r\n\x1a\n"):
            yield "expected the generated sleeve screenshot"
        return
    if b"\0" in data:
        yield "binary data"
        return
    try:
        text = data.decode("utf-8")
    except UnicodeDecodeError:
        yield "expected UTF-8 source"
        return
    if LOCAL_PATH.search(text):
        yield "absolute machine path"
    if re.search(r"-----BEGIN (?:\w+ )*PRIVATE KEY-----", text):
        yield "key material"
    if name == "preview/lab.html" and text.count("{{wasm}}") != 1:
        yield "commit the template, never a packaged lab"
    if not name.endswith(".md"):
        return
    for markdown, html in LINK.findall(text):
        link = (markdown or html).split("#", 1)[0]
        if not link or link.startswith(("https://", "http://", "mailto:")):
            continue
        target = posixpath.normpath(posixpath.join(posixpath.dirname(name), link))
        if target not in paths:
            yield f"missing tracked link target {target}"


def main():
    rows = list(index())
    paths = {name for name, *_ in rows}
    paths.update(str(parent) for name, *_ in rows for parent in PurePosixPath(name).parents)
    errors = []
    with subprocess.Popen(["git", "cat-file", "--batch"], cwd=ROOT,
                          stdin=subprocess.PIPE, stdout=subprocess.PIPE) as git:
        for name, mode, oid, stage in rows:
            path = PurePosixPath(name)
            if stage != "0" or mode not in ("100644", "100755"):
                errors.append(f"{name}: expected an ordinary tracked file")
                continue
            if ({"target", "local", "node_modules", "__pycache__"} & set(path.parts)
                    or path.name.startswith(".env")
                    or (name not in SPECIAL and name != SCREENSHOT and path.suffix not in TEXT)):
                errors.append(f"{name}: review before including this path or file type")
                continue
            git.stdin.write(oid.encode() + b"\n")
            git.stdin.flush()
            _, kind, size = git.stdout.readline().split()
            if kind != b"blob":
                raise ValueError(f"{name}: unexpected Git object")
            data = git.stdout.read(int(size))
            if git.stdout.read(1) != b"\n":
                raise ValueError(f"{name}: incomplete Git response")
            errors.extend(f"{name}: {reason}" for reason in inspect(name, data, paths))
        git.stdin.close()
        if git.wait():
            raise SystemExit("Could not read the Git index")
    if errors:
        raise SystemExit("\n".join(errors))
    print(f"Checked {len(rows)} indexed files and their local documentation links.")


if __name__ == "__main__":
    main()
