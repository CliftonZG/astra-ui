"""Enforce the Rust module limits in AGENTS.md for first-party source files."""
from pathlib import Path
import sys


def violations():
    root = Path(__file__).resolve().parents[1]
    for folder in ("core", "crates"):
        for package in sorted((root / folder).iterdir()):
            src = package / "src"
            count = len(list(src.glob("*.rs")))
            if count > 8:
                yield f"{src.relative_to(root)}: {count} root modules; group related files in folders (limit 8)"
            for file in sorted(package.rglob("*.rs")):
                if "target" in file.relative_to(package).parts:
                    continue
                lines = len(file.read_bytes().splitlines())
                if lines > 500:
                    yield f"{file.relative_to(root)}: {lines} lines; extract a focused module (limit 500)"


if __name__ == "__main__":
    issues = list(violations())
    for issue in issues:
        print(issue, file=sys.stderr)
    sys.exit(bool(issues))
