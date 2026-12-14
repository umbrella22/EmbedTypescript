#!/usr/bin/env python3
"""Build source examples into a new tree of precompiled applications."""
import argparse
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path, help="new directory")
    parser.add_argument("--app", type=Path, help="one source application")
    parser.add_argument("--compiler", type=Path, help="existing native embedts executable")
    args = parser.parse_args()
    output = args.output.absolute()
    if output.exists(): raise ValueError(f"output already exists: {output}")
    compiler = args.compiler.resolve() if args.compiler else Path(subprocess.check_output(
        ["node", str(ROOT / "typescript/packages/builder/bin/toolchain.mjs"), "path"],
        cwd=ROOT / "typescript", text=True).strip())
    manifests = [args.app.resolve() / "launcher.json"] if args.app else [
        ROOT / "typescript/examples" / name / "launcher.json"
        for name in ("hello", "games/2048", "games/dino", "games/flappy", "games/snake",
                     "tools/photo", "system-demo", "motion-lab")
    ]
    output.parent.mkdir(parents=True, exist_ok=True)
    temporary = Path(tempfile.mkdtemp(prefix=f".{output.name}-", dir=output.parent))
    try:
        reports, identities = [], set()
        for manifest in manifests:
            with tempfile.TemporaryDirectory(prefix="embedts-app-") as stage:
                payload = Path(stage) / "payload"
                subprocess.run([str(compiler), "app", str(manifest.parent), "--out", str(payload)], cwd=ROOT, check=True)
                report = json.loads((payload / "build-report.json").read_text())
                item = report["applications"][0]
                item["sdk"] = report["sdk"]
                identity = item["id"]
                if identity in identities: raise ValueError(f"duplicate application id: {identity}")
                identities.add(identity)
                source_relative = manifest.parent.relative_to(ROOT / "typescript/examples") if not args.app else None
                relative = Path(identity) if args.app else (
                    Path(*source_relative.parts[:-1]) / identity if len(source_relative.parts) > 1
                    else Path("examples") / identity
                )
                destination = temporary / relative
                destination.parent.mkdir(parents=True, exist_ok=True)
                shutil.copytree(payload / identity, destination)
                item["source"] = str(manifest.parent) if args.app else manifest.parent.relative_to(ROOT).as_posix()
                item["directory"] = relative.as_posix()
                reports.append(item)
        (temporary / "build-report.json").write_text(json.dumps({"target":"s31","toolchain":json.loads(subprocess.check_output([str(compiler), "--version"])),"applications":reports},indent=2)+"\n")
        os.rename(temporary, output)
    except BaseException:
        shutil.rmtree(temporary)
        raise
    print(f"{len(reports)} applications -> {output}")

if __name__ == "__main__": main()
