"""Check the workflows' supply chain (INF-2, INF-4).

    python3 ci/check_workflow_pins.py [--root .]
    python3 ci/check_workflow_pins.py --self-test

* Every `uses:` of an action names a full commit SHA (40 hex digits), not a tag or a branch that can move, and a comment after it names the version (`# v4.4.0`). The job that
  holds the Docker Hub token and the one that gets the 1Password service account token run third-party actions: a retagged action would read them.
* A manual run of docker-publish.yml pushes only from the default branch or a version tag (the `if:` of the push job says so), and the deploy hook is read from the environment in
  the shell, not pasted into the script with `${{ }}`.

Standard library only; mypy --strict clean, no typing.Any.
"""

from __future__ import annotations

import re
import sys
from pathlib import Path

USES = re.compile(r"^\s*(?:-\s+)?uses:\s*(\S+?)(?:@(\S+))?(?:\s+#\s*(.*))?\s*$")
SHA = re.compile(r"[0-9a-f]{40}")
VERSION_COMMENT = re.compile(r"v?\d+(\.\d+)*\S*")


def check_pins(name: str, text: str) -> list[str]:
    problems: list[str] = []
    for number, line in enumerate(text.splitlines(), start=1):
        if line.lstrip().startswith("#"):
            continue
        m = USES.match(line)
        if m is None:
            continue
        action, ref, comment = m.group(1), m.group(2), m.group(3)
        if action.startswith("./"):
            continue
        if ref is None or SHA.fullmatch(ref) is None:
            problems.append(f"{name}:{number}: {action} is pinned to {ref!r}, not to a full commit SHA")
        elif comment is None or VERSION_COMMENT.match(comment.strip()) is None:
            problems.append(f"{name}:{number}: {action}@{ref[:8]}... has no version in a comment (`# v4.4.0`)")
    return problems


def check_publish(text: str) -> list[str]:
    problems: list[str] = []
    guard = [ln for ln in text.splitlines() if ln.lstrip().startswith("if:") and "workflow_dispatch" in ln]
    if not any("github.event.repository.default_branch" in ln and "refs/tags/" in ln and "github.event_name != 'workflow_dispatch'" in ln for ln in guard):
        problems.append("docker-publish.yml: the push job does not limit a manual run to the default branch or a version tag")
    for number, line in enumerate(text.splitlines(), start=1):
        if "DEV_DEPLOY_HOOK" in line and "${{" in line and not line.lstrip().startswith("#"):
            problems.append(f"docker-publish.yml:{number}: the deploy hook is pasted into the script with ${{{{ }}}}; read it from the environment")
    if "timeout-minutes" not in text.split("Deploy-develop:", 1)[-1]:
        problems.append("docker-publish.yml: the deploy job has no timeout-minutes")
    return problems


def check(root: Path) -> list[str]:
    problems: list[str] = []
    files = sorted((root / ".github" / "workflows").glob("*.yml"))
    if not files:
        return [f"no workflow under {root}/.github/workflows"]
    for f in files:
        text = f.read_text(encoding="utf-8")
        problems += check_pins(f.name, text)
        if f.name == "docker-publish.yml":
            problems += check_publish(text)
    return problems


GOOD_SHA = "11d5960a326750d5838078e36cf38b85af677262"
GOOD_PUBLISH = """
jobs:
  Push-Images:
    if: ${{ (github.repository == 'x' || github.event_name == 'workflow_dispatch') && (github.event_name != 'workflow_dispatch' || github.ref_name == github.event.repository.default_branch || startsWith(github.ref, 'refs/tags/')) }}
    steps:
      - uses: actions/checkout@""" + GOOD_SHA + """ # v4.4.0
  Deploy-develop:
    timeout-minutes: 10
    steps:
      - run: curl --fail -- "$DEV_DEPLOY_HOOK"
"""


def self_test() -> int:
    failures: list[str] = []

    def expect(label: str, problems: list[str], fragment: str | None) -> None:
        if fragment is None and problems:
            failures.append(f"{label}: expected a pass, got {problems}")
        if fragment is not None and not any(fragment in p for p in problems):
            failures.append(f"{label}: expected a problem containing {fragment!r}, got {problems}")

    expect("good", check_pins("w.yml", GOOD_PUBLISH) + check_publish(GOOD_PUBLISH), None)
    expect("a tag", check_pins("w.yml", "      - uses: actions/checkout@v4\n"), "not to a full commit SHA")
    expect("a branch", check_pins("w.yml", "      - uses: actions/checkout@main\n"), "not to a full commit SHA")
    expect("no ref", check_pins("w.yml", "      - uses: actions/checkout\n"), "not to a full commit SHA")
    expect("a short sha", check_pins("w.yml", "      - uses: actions/checkout@11d5960 # v4\n"), "not to a full commit SHA")
    expect("no version comment", check_pins("w.yml", f"      - uses: actions/checkout@{GOOD_SHA}\n"), "no version in a comment")
    expect("a local action is not pinned", check_pins("w.yml", "      - uses: ./.github/actions/x\n"), None)
    expect("a commented use is ignored", check_pins("w.yml", "      # uses: actions/checkout@v4\n"), None)
    expect("the dispatch guard is gone", check_publish(GOOD_PUBLISH.replace("github.event_name != 'workflow_dispatch' || ", "")), "does not limit a manual run")
    expect("the hook is pasted", check_publish(GOOD_PUBLISH.replace('"$DEV_DEPLOY_HOOK"', "${{ env.DEV_DEPLOY_HOOK }}")), "pasted into the script")
    expect("no timeout", check_publish(GOOD_PUBLISH.replace("    timeout-minutes: 10\n", "")), "no timeout-minutes")
    for f in failures:
        print("SELF-TEST FAILED:", f)
    if not failures:
        print("self-test ok (11 cases)")
    return 1 if failures else 0


def main(argv: list[str]) -> int:
    if "--self-test" in argv:
        return self_test()
    root = Path(__file__).resolve().parent.parent
    args = iter(argv[1:])
    for a in args:
        if a == "--root":
            root = Path(next(args))
        else:
            print(__doc__)
            return 2
    problems = check(root)
    for p in problems:
        print(p)
    if not problems:
        print(f"ok: every action of {len(list((root / '.github' / 'workflows').glob('*.yml')))} workflows is pinned by commit SHA, and the publish workflow limits a manual run")
    return 1 if problems else 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv))
