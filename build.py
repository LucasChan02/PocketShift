"""Package the source and a portable Python application without bundling any binaries."""

import argparse
import zipapp
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent
RUNTIME = {"media.py", "pocketshift.py", "server.py", "devices.py"}
DOCS = {
    "README.md",
    "REFERENCE.md",
    "sony_reference.py",
    "reference.json",
    "build.py",
    "Start.cmd",
    "Start.command",
}


def included(path, app=False):
    if path.name.startswith(".") or "__pycache__" in path.parts:
        return False
    if path.as_posix() in RUNTIME or path.parts[0] in ("web", "design"):
        return True
    if app:
        return False
    return path.as_posix() in DOCS or (path.parts[0] == "tests" and path.suffix == ".py")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("-o", "--output", type=Path, default=ROOT.parent)
    args = parser.parse_args()
    out = args.output.resolve()
    out.mkdir(parents=True, exist_ok=True)
    base = out / "PocketShift-661"
    app = base.with_suffix(".pyz")
    # The pyz includes the web assets and the Carbon and IBM Plex notices.
    zipapp.create_archive(
        ROOT,
        app,
        interpreter="/usr/bin/env python3",
        main="pocketshift:launch",
        filter=lambda path: included(path, True),
        compressed=True,
    )
    with zipfile.ZipFile(
        base.with_suffix(".zip"), "w", compression=zipfile.ZIP_DEFLATED, compresslevel=9
    ) as archive:
        for f in sorted(ROOT.rglob("*")):
            rel = f.relative_to(ROOT)
            if f.is_file() and included(rel):
                archive.write(f, base.name + "/" + rel.as_posix())
    for file in (app, base.with_suffix(".zip")):
        with zipfile.ZipFile(file) as z:
            if bad := z.testzip():
                raise ValueError(f"{file} contains a corrupt entry {bad}")
            print(file, "-", len(z.namelist()), "entries")


if __name__ == "__main__":
    main()
