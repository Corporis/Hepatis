#!/usr/bin/env python3
"""The gate every commit passes: format, lints, tests, crate boundaries.

    python3 scripts/check.py            # everything
    python3 scripts/check.py --staged   # what the pre-commit hook runs (the same)
"""
import subprocess
import sys

JOBS = [
    ("fmt", ["cargo", "fmt", "--all", "--check"]),
    ("clippy", ["cargo", "clippy", "--workspace", "--all-targets", "--", "-D", "warnings"]),
    ("test", ["cargo", "test", "--workspace"]),
]

# The off-screen pictures for agents and the README (`--snapshot`), built only
# with their feature: checked here so that they keep compiling. macOS only, as
# they draw with the Mac's headless renderer.
if sys.platform == "darwin":
    JOBS.append((
        "clippy snapshot",
        ["cargo", "clippy", "-p", "hepatis", "--features", "snapshot", "--", "-D", "warnings"],
    ))

# Logic crates never pull in a UI toolkit or an Apple framework binding.
PURE = ["hepatis-core"]
FORBIDDEN = ("gpui", "objc2")


def run(name, cmd):
    print(f"── {name}: {' '.join(cmd)}", flush=True)
    return subprocess.run(cmd).returncode == 0


def boundaries():
    ok = True
    for crate in PURE:
        tree = subprocess.run(
            ["cargo", "tree", "-p", crate, "-e", "normal", "--prefix", "none"],
            capture_output=True, text=True,
        )
        if tree.returncode != 0:
            print(f"✗ cargo tree -p {crate} failed")
            ok = False
            continue
        for line in tree.stdout.splitlines():
            if line.startswith(FORBIDDEN):
                print(f"✗ {crate} depends on {line.split()[0]}")
                ok = False
    print("── boundaries:", "ok" if ok else "FAILED")
    return ok


def main():
    failed = [name for name, cmd in JOBS if not run(name, cmd)]
    if not boundaries():
        failed.append("boundaries")
    if failed:
        print("FAILED:", ", ".join(failed))
        sys.exit(1)
    print("all checks passed")


if __name__ == "__main__":
    main()
