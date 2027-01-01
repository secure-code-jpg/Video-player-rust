"""Generate Flatpak's offline crates.io sources from the committed Cargo.lock."""

import json
import re
import tempfile
import tomllib
from pathlib import Path

with open("Cargo.lock", "rb") as lock:
    packages = tomllib.load(lock)["package"]

sources = []
for package in packages:
    if "source" not in package:  # Local workspace crate
        continue
    if package["source"] != "registry+https://github.com/rust-lang/crates.io-index":
        raise SystemExit("Only locked crates.io sources are supported")
    name, version, checksum = package["name"], package["version"], package["checksum"]
    if not (
        re.fullmatch(r"[A-Za-z0-9_-]{1,64}", name)
        and re.fullmatch(r"[0-9][A-Za-z0-9.+_-]*", version)
        and re.fullmatch(r"[0-9a-f]{64}", checksum)
    ):
        raise SystemExit("Invalid crate name, version or SHA-256 in Cargo.lock")

    dest = f"cargo/vendor/{name}-{version}"
    sources.append({
        "type": "archive",
        "archive-type": "tar-gzip",
        "url": f"https://static.crates.io/crates/{name}/{name}-{version}.crate",
        "sha256": checksum,
        "dest": dest,
    })
    sources.append({
        "type": "inline",
        "contents": json.dumps({"package": checksum, "files": {}}),
        "dest": dest,
        "dest-filename": ".cargo-checksum.json",
    })

sources.append({
    "type": "inline",
    "contents": '[source.crates-io]\nreplace-with = "vendored-sources"\n\n'
                '[source.vendored-sources]\ndirectory = "cargo/vendor"\n',
    "dest-filename": "config.toml",
    "dest": ".cargo",
})

output = Path("flatpak/cargo-sources.json")
with tempfile.NamedTemporaryFile("w", dir=output.parent, delete=False) as tmp:
    json.dump(sources, tmp, indent=4)
    tmp.write("\n")
Path(tmp.name).replace(output)
