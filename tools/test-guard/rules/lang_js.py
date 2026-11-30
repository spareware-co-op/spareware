"""Reads JavaScript tests for the guard (.mjs, .js, .cjs), through acorn, a real parser (MIT), run in Node.

The parsing is in js_facts.mjs beside this file (read its header for what a test, a section and an
assertion are). This file starts Node on it, once for the old text and once for the new, and turns
the answer into the guard's units. Node is on the pull request's runner; the job installs acorn
at the version the browser test pins, and tells this file where with TEST_GUARD_MODULES (a folder
that holds node_modules/acorn). If Node or acorn is missing the file is reported as unreadable,
never passed: the guard does not guess.
A JavaScript file is a test file when "test" or "spec" is in its path (two_browsers.mjs is, by its
folder). TypeScript is not read (acorn does not parse it).
Depends on: core.py, Node, acorn.
"""
from __future__ import annotations

import hashlib
import json
import os
import shutil
import subprocess
from pathlib import Path

from core import ReadError, Unit, is_test_path, register_units

HELPER = Path(__file__).with_name("js_facts.mjs")


def _node() -> str:
    found = shutil.which("node") or shutil.which("node.exe")
    if found is None:
        raise ReadError("Node is not on this machine")
    return found


def read(text: str) -> dict[str, Unit]:
    modules = os.environ.get("TEST_GUARD_MODULES", "")
    if not modules:
        raise ReadError("TEST_GUARD_MODULES is not set (the folder that holds node_modules/acorn)")
    done = subprocess.run(
        [_node(), "--input-type=module", "--eval", HELPER.read_text(encoding="utf-8")],
        input=json.dumps({"source": text, "modules": modules}).encode("utf-8"),
        capture_output=True,
        check=False,
        timeout=120,
    )
    try:
        answer = json.loads(done.stdout.decode("utf-8"))
    except ValueError as why:
        raise ReadError(f"Node gave no answer: {done.stderr.decode(errors='replace')[:200]}") from why
    if "error" in answer:
        raise ReadError(answer["error"])
    units: dict[str, Unit] = {}
    for raw in answer["units"]:
        if raw["name"] == "(top of the file)" and not raw["assertions"]:
            continue
        units[raw["name"]] = Unit(
            raw["name"],
            raw["line"],
            assertions=raw["assertions"],
            guarded=set(raw["guarded"]),
            marks={f"`{m}`" for m in raw["marks"]},
            fingerprint=hashlib.sha256(raw["source"].encode()).hexdigest() if raw["source"] else "",
        )
    return units


def applies(path: str) -> bool:
    return path.lower().rsplit(".", 1)[-1] in ("mjs", "js", "cjs") and (
        is_test_path(path) or "test" in path.lower() or "spec" in path.lower()
    )


register_units(["mjs", "js", "cjs"], read, applies)
