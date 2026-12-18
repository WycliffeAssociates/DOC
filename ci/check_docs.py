"""Check that the documentation and the crate descriptions say what the repository holds.

    python3 ci/check_docs.py [--root .]
    python3 ci/check_docs.py --self-test

Each rule is a way the text drifted from the code once (the review of rs-default, group 6):

* The services of `docker-compose.yml` are the services the README table and the RUNBOOK's service table name, and the number the README gives is the number of services.
* The scripture-kitchen version the README, docs/planning/README.p6.md and rust-toolchain.toml name is the pin of `scripts/fetch-kitchen.sh`, and `ci.yml` and `core.Dockerfile` pin the same.
* The documents (`*.md`, `.env.example`) do not name the Python-compatible switch (its mode name, its `DOC_*_COMPAT` variables, its request header and its Cargo feature).
* The files that README.md and docs/RUNBOOK.md name between backticks are in the repository (DOC's own Python files, named as such, are listed below).
* No crate says it is the only one that names kitchen, and none says it builds for wasm (nothing builds for wasm here).
* No file names a file that is not in the repository (the names the comments once carried).

Standard library only; mypy --strict clean, no typing.Any.
"""

from __future__ import annotations

import os
import re
import sys
from pathlib import Path

SKIP_DIRS = {"target", "node_modules", ".git", "scratch", "_exp", "python-platform", ".svelte-kit"}

# files of DOC's own Python platform that the RUNBOOK names as what DOC does (the platform is archived by a tag, not in the tree), and a file the reader makes
PYTHON_PLATFORM_NAMES = {"email_utils.py", "backend/stet/domain/strings.py", "docker-compose.override.yml"}

SWITCH = re.compile(r"\bas_built\b|\bDOC_[A-Z]+_COMPAT\b|\bX-Doc-Mode\b|`python-parity`")
ONLY_KITCHEN = re.compile(
    r"the only crate that (?:imports|names)|single place that imports scripture-kitchen|Nothing outside this crate names a kitchen type",
    re.IGNORECASE,
)
WASM = re.compile(r"wasm", re.IGNORECASE)
KITCHEN_VERSION = re.compile(r"\bkitchen v(\d+\.\d+\.\d+)\b|\bscripture-kitchen v(\d+\.\d+\.\d+)\b")
NAMED_PATH = re.compile(r"`([A-Za-z0-9_./\-]+\.(?:rs|py|sh|yml|yaml|md|json|toml|ts|tsv|conf|txt|svelte))`")
# names of files that comments once carried and that are not in the repository
GONE = ("harness/tests/p3b.rs", "oracle/gen_tables.py", "TEMPORARY-BRIDGE", "scripts/stack-p7.sh", "p6rs/")
WASM_CRATES = ("doc-model", "doc-md", "doc-interleave", "doc-books", "doc-request")


def compose_services(text: str) -> list[str]:
    """The service names of a compose file (the keys under the top-level `services:`; a text scan: the file is plain block-style YAML)."""
    names: list[str] = []
    inside = False
    for line in text.splitlines():
        if re.match(r"^services:\s*$", line):
            inside = True
            continue
        if inside and re.match(r"^\S", line) and not line.startswith("#"):
            break
        m = re.match(r"^  ([a-z][a-z0-9-]*):\s*$", line)
        if inside and m is not None:
            names.append(m.group(1))
    return names


def readme_services(text: str) -> tuple[list[str], int | None]:
    """The services the README's `docker-compose.yml` row lists, and the number it gives ("exactly these eight services")."""
    for line in text.splitlines():
        if line.startswith("| `docker-compose.yml` |"):
            m = re.search(r"\(([^:()]*): exactly these (\w+) services", line)
            if m is None:
                return [], None
            words = ["zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve"]
            n = words.index(m.group(2)) if m.group(2) in words else None
            return [s.strip() for s in m.group(1).split(",")], n
    return [], None


def runbook_services(text: str) -> list[str]:
    """The first column of the RUNBOOK's service table (the rows after the `| Service |` header)."""
    names: list[str] = []
    inside = False
    for line in text.splitlines():
        if line.startswith("| Service |"):
            inside = True
            continue
        if inside:
            m = re.match(r"^\| `([a-z][a-z0-9-]*)` \|", line)
            if m is not None:
                names.append(m.group(1))
            elif not line.startswith("|"):
                break
    return names


def check_services(compose: str, readme: str, runbook: str) -> list[str]:
    problems: list[str] = []
    want = compose_services(compose)
    listed, number = readme_services(readme)
    if sorted(listed) != sorted(want):
        problems.append(f"README.md: the docker-compose.yml row lists {listed}, the file defines {want}")
    if number != len(want):
        problems.append(f"README.md: the docker-compose.yml row says {number} services, the file defines {len(want)}")
    table = runbook_services(runbook)
    if sorted(table) != sorted(want):
        problems.append(f"docs/RUNBOOK.md: the service table lists {table}, docker-compose.yml defines {want}")
    return problems


def kitchen_pin(fetch_script: str) -> str | None:
    m = re.search(r"KITCHEN_REF:-v(\d+\.\d+\.\d+)", fetch_script)
    return m.group(1) if m is not None else None


def check_kitchen(pin: str | None, files: dict[str, str]) -> list[str]:
    """`files`: the text of README.md, docs/planning/README.p6.md, rust-toolchain.toml, ci.yml (`KITCHEN_REF: vX`) and core.Dockerfile (`ARG KITCHEN_REF=vX`) by name."""
    if pin is None:
        return ["scripts/fetch-kitchen.sh: no `KITCHEN_REF:-vX.Y.Z` pin found"]
    problems: list[str] = []
    for name in ("README.md", "docs/planning/README.p6.md", "rust-toolchain.toml"):
        for number, line in enumerate(files.get(name, "").splitlines(), start=1):
            if "first found" in line:
                continue  # the version at which the floor was first found is history, and says so
            for hit in KITCHEN_VERSION.finditer(line):
                found = hit.group(1) or hit.group(2)
                if found != pin:
                    problems.append(f"{name}:{number}: names kitchen v{found}, the pin is v{pin}")
    for name, pattern in (("ci.yml", r"KITCHEN_REF:\s*v(\d+\.\d+\.\d+)"), ("core.Dockerfile", r"ARG KITCHEN_REF=v(\d+\.\d+\.\d+)")):
        m = re.search(pattern, files.get(name, ""))
        if m is None or m.group(1) != pin:
            problems.append(f"{name}: the kitchen pin is {m.group(1) if m else None}, scripts/fetch-kitchen.sh pins v{pin}")
    return problems


def check_switch(name: str, text: str) -> list[str]:
    return [f"{name}:{n}: names the Python-compatible switch ({m.group(0)})" for n, line in enumerate(text.splitlines(), start=1) for m in SWITCH.finditer(line)]


def check_named_paths(name: str, text: str, tracked: set[str]) -> list[str]:
    problems: list[str] = []
    seen: set[str] = set()
    for m in NAMED_PATH.finditer(text):
        p = m.group(1)
        if p in seen or p in PYTHON_PLATFORM_NAMES:
            continue
        seen.add(p)
        if p not in tracked and not any(t.endswith("/" + p) for t in tracked):
            problems.append(f"{name}: names `{p}`, which is not in the repository")
    return problems


def check_claims(name: str, text: str, wasm: bool) -> list[str]:
    problems: list[str] = []
    for n, line in enumerate(text.splitlines(), start=1):
        if ONLY_KITCHEN.search(line):
            problems.append(f"{name}:{n}: says it is the only place that names kitchen (five crates have a path dependency on it)")
        if wasm and WASM.search(line):
            problems.append(f"{name}:{n}: says it builds for wasm (nothing builds for wasm here)")
    return problems


def check_gone(name: str, text: str) -> list[str]:
    return [
        f"{name}:{n}: names {g}, which is not in the repository"
        for n, line in enumerate(text.splitlines(), start=1)
        for g in GONE
        if g in line and "is not in the repository" not in line
    ]


def read(path: Path) -> str:
    try:
        return path.read_text(encoding="utf-8")
    except (OSError, UnicodeDecodeError):
        return ""


def walk(root: Path, sub: str, suffixes: tuple[str, ...]) -> list[Path]:
    """The files below `root/sub` with one of the suffixes, not descending into the directories of SKIP_DIRS (the build output and scratch trees are huge)."""
    out: list[Path] = []
    base = root / sub
    if not base.is_dir():
        return out
    for current, dirs, names in os.walk(base):
        dirs[:] = sorted(d for d in dirs if d not in SKIP_DIRS)
        for name in sorted(names):
            if Path(name).suffix in suffixes:
                out.append(Path(current) / name)
    return out


def run(root: Path) -> list[str]:
    problems: list[str] = []
    compose = read(root / "docker-compose.yml")
    problems += check_services(compose, read(root / "README.md"), read(root / "docs" / "RUNBOOK.md"))
    files = {
        "README.md": read(root / "README.md"),
        "docs/planning/README.p6.md": read(root / "docs" / "planning" / "README.p6.md"),
        "rust-toolchain.toml": read(root / "rust-toolchain.toml"),
        "ci.yml": read(root / ".github" / "workflows" / "ci.yml"),
        "core.Dockerfile": read(root / "containers" / "core.Dockerfile"),
    }
    problems += check_kitchen(kitchen_pin(read(root / "scripts" / "fetch-kitchen.sh")), files)
    docs = [root / "README.md", root / ".env.example"] + walk(root, "docs", (".md",)) + walk(root, "crates", (".md",))
    for path in docs:
        problems += check_switch(str(path.relative_to(root)), read(path))
    sources = walk(root, "crates", (".rs", ".toml"))
    tracked = {str(p.relative_to(root)) for p in walk(root, ".", (".rs", ".py", ".sh", ".yml", ".yaml", ".md", ".json", ".toml", ".ts", ".tsv", ".conf", ".txt", ".svelte"))}
    for name in ("README.md", "docs/RUNBOOK.md"):
        problems += check_named_paths(name, read(root / name), tracked)
    for path in sources:
        rel = str(path.relative_to(root))
        text = read(path)
        wasm = any(rel.startswith(f"crates/{c}/") and (rel.endswith("Cargo.toml") or rel.endswith("src/lib.rs")) for c in WASM_CRATES)
        problems += check_claims(rel, text, wasm)
        problems += check_gone(rel, text)
    for path in docs:
        problems += check_gone(str(path.relative_to(root)), read(path))
    return problems


SELF_COMPOSE = "services:\n  api:\n    image: x\n  worker:\n    image: y\nvolumes:\n  v:\n"
SELF_README = "| `docker-compose.yml` | the system (api, worker: exactly these two services, no Python service); limits |\n"
SELF_RUNBOOK = "| Service | Image |\n|---|---|\n| `api` | a |\n| `worker` | b |\n\ntext\n"


def self_test() -> int:
    failures: list[str] = []

    def expect(label: str, got: list[str], want_some: bool) -> None:
        if bool(got) != want_some:
            failures.append(f"{label}: got {got}")

    expect("services agree", check_services(SELF_COMPOSE, SELF_README, SELF_RUNBOOK), False)
    expect("a service the README omits", check_services(SELF_COMPOSE, SELF_README.replace("api, worker", "api"), SELF_RUNBOOK), True)
    expect("a number that is not the count", check_services(SELF_COMPOSE, SELF_README.replace("two", "five"), SELF_RUNBOOK), True)
    expect("a service the RUNBOOK omits", check_services(SELF_COMPOSE, SELF_README, SELF_RUNBOOK.replace("| `worker` | b |\n", "")), True)
    pin = kitchen_pin("ref=${KITCHEN_REF:-v0.1.29}")
    files = {"README.md": "scripture-kitchen v0.1.29", "ci.yml": "KITCHEN_REF: v0.1.29", "core.Dockerfile": "ARG KITCHEN_REF=v0.1.29"}
    expect("kitchen pin agrees", check_kitchen(pin, files), False)
    expect("a README that names another version", check_kitchen(pin, {**files, "README.md": "scripture-kitchen v0.1.24"}), True)
    expect("history is allowed", check_kitchen(pin, {**files, "rust-toolchain.toml": "It was first found at kitchen v0.1.24"}), False)
    expect("a Dockerfile with another pin", check_kitchen(pin, {**files, "core.Dockerfile": "ARG KITCHEN_REF=v0.1.30"}), True)
    expect("the switch named", check_switch("x.md", "the `as_built` set"), True)
    expect("the variable named", check_switch("x.md", "DOC_STET_COMPAT=-flag"), True)
    expect("the oracle feature is not the switch", check_switch("x.md", "the feature `python-parity-oracle`"), False)
    expect("a file that is there", check_named_paths("x.md", "see `ci/a.py`", {"ci/a.py"}), False)
    expect("a file that is not", check_named_paths("x.md", "see `ci/b.py`", {"ci/a.py"}), True)
    expect("only crate", check_claims("c", "description = \"The only crate that imports scripture-kitchen\"", False), True)
    expect("wasm in a crate that must not claim it", check_claims("c", "Builds for wasm.", True), True)
    expect("wasm elsewhere (kitchen's own words)", check_claims("c", "its wasm wall", False), False)
    expect("a gone file", check_gone("c", "// a test in `harness/tests/p3b.rs`"), True)
    expect("a gone file that says it is gone", check_gone("c", "oracle/gen_tables.py is not in the repository"), False)
    for f in failures:
        print("self-test FAILED:", f)
    print("self-test:", "ok" if not failures else f"{len(failures)} failure(s)")
    return 1 if failures else 0


def main(argv: list[str]) -> int:
    if "--self-test" in argv:
        return self_test()
    root = Path(argv[argv.index("--root") + 1]) if "--root" in argv else Path(".")
    problems = run(root)
    for p in problems:
        print(f"::error::{p}")
    print(f"docs check: {len(problems)} problem(s)")
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
