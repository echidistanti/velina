#!/usr/bin/env python3
"""Writes the licences of all that ends up in the program: licences.py <file> <target>. Fails if one is not known to be fine."""
import json
import pathlib
import re
import subprocess
import sys

# What asks for nothing more than its text, or its source, to be passed on.
FINE = set("MIT MIT-0 Apache-2.0 BSD-2-Clause BSD-3-Clause ISC Zlib 0BSD CC0-1.0 Unlicense BSL-1.0 Unicode-3.0 MPL-2.0".split())
NAMED = re.compile(r"(?i)(licen[cs]e|copying|notice|unlicense|ofl)[^/]*(?<!\.rs)(?<!\.toml)$")
TARGET = sys.argv[2]

meta = json.loads(
    subprocess.check_output(
        ["cargo", "metadata", "--locked", "--format-version", "1", "--filter-platform", TARGET]
    )
)
nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
packages = {p["id"]: p for p in meta["packages"]}
# From Velina down, without what only builds or tests it.
used, waiting = set(), [meta["resolve"]["root"]]
while waiting:
    one = waiting.pop()
    if one not in used:
        used.add(one)
        waiting += [d["pkg"] for d in nodes[one]["deps"] if any(k["kind"] is None for k in d["dep_kinds"])]
used.discard(meta["resolve"]["root"])


def fine(licence):
    """Of alternatives one is enough; joined, all are needed."""
    plain = re.sub(r"\s+WITH\s+\S+", "", licence.replace("/", " OR "))
    words = re.sub(r"[A-Za-z0-9.\-]+", lambda m: m[0].lower() if m[0] in ("OR", "AND") else str(m[0] in FINE), plain)
    return bool(re.fullmatch(r"(True|False|and|or|[() ])+", words)) and eval(words)


texts, silent, bad = {}, [], []
for p in sorted((packages[i] for i in used), key=lambda p: (p["name"], p["version"])):
    name, licence = f"{p['name']} {p['version']}", p["license"] or ""
    if not fine(licence):
        bad.append(f"{name}: {licence or 'no licence'}")
    folder = pathlib.Path(p["manifest_path"]).parent
    # Also deeper down: fonts have their own.
    files = sorted(f for f in folder.rglob("*") if f.is_file() and NAMED.match(f.name) and "tests" not in f.parts)
    if p["source"].startswith("git+"):
        # One repository with many packages keeps them at its root.
        root = next((up for up in folder.parents if (up / ".git").exists()), folder)
        files += sorted(f for f in root.iterdir() if f.is_file() and NAMED.match(f.name))
    for f in files:
        texts.setdefault(f.read_text("utf-8", "replace").strip(), []).append(f"{name} ({licence})")
    if not files:
        silent.append(f"{name} ({licence}) {', '.join(p['authors'])} {p['repository'] or ''}".rstrip())
if bad:
    sys.exit("Licences to look at:\n" + "\n".join(bad))

line = "\n\n" + "=" * 100 + "\n\n"
out = ["Velina contains the work of others, listed here with the licences it came under."]
out += ["\n".join(dict.fromkeys(names)) + "\n\n" + text for text, names in texts.items()]
out.append("These came without a text of their own, under the licence named beside each:\n\n" + "\n".join(silent))
pathlib.Path(sys.argv[1]).write_text(line.join(out) + "\n", "utf-8")
print(f"{len(used)} packages, {len(texts)} texts, {len(silent)} without one")
