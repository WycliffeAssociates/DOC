"""Check the workflows' supply chain (INF-2, INF-4) and the triggers of ci.yml (R-04).

    python3 ci/check_workflow_pins.py [--root .]
    python3 ci/check_workflow_pins.py --self-test

* Every `uses:` of an action names a full commit SHA (40 hex digits), not a tag or a branch that can move, and a comment after it names the version (`# v4.4.0`). The job that
  holds the Docker Hub token and the one that gets the 1Password service account token run third-party actions: a retagged action would read them.
* A manual run of docker-publish.yml pushes only from the default branch or a version tag (the `if:` of the push job says so), and the deploy hook is read from the environment in
  the shell, not pasted into the script with `${{ }}`.

* ci.yml runs on a push to the default branch (doc-dev.walink.org) and on a pull request into it, and nothing in it uses `pull_request_target` or a secret: a pull request from a
  fork runs the code it brings, so it must not have a secret to read. (docker-publish.yml relies on ci.yml having run on the pull request: it does not re-run the tests.)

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


def trigger_branches(text: str) -> dict[str, list[str]]:
    """The `branches:` list of each event under the workflow's top-level `on:` (text scan: the file is a plain block-style YAML document)."""
    events: dict[str, list[str]] = {}
    in_on = False
    event: str | None = None
    in_branches = False
    for line in text.splitlines():
        if not line.strip() or line.lstrip().startswith("#"):
            continue
        indent = len(line) - len(line.lstrip())
        if indent == 0:
            in_on = line.split("#")[0].strip() == "on:"
            event, in_branches = None, False
            continue
        if not in_on:
            continue
        content = line.split("#")[0].strip()
        if indent == 2 and content.endswith(":"):
            event, in_branches = content[:-1], False
            events.setdefault(event, [])
        elif event is not None and indent == 4 and content.endswith(":"):
            in_branches = content == "branches:"
        elif event is not None and in_branches and content.startswith("- "):
            events[event].append(content[2:].strip().strip("\"'"))
    return events


def check_ci(text: str) -> list[str]:
    problems: list[str] = []
    events = trigger_branches(text)
    if "doc-dev.walink.org" not in events.get("push", []):
        problems.append("ci.yml: no push trigger on doc-dev.walink.org (docker-publish.yml publishes from it and relies on ci.yml having run)")
    if "doc-dev.walink.org" not in events.get("pull_request", []):
        problems.append("ci.yml: no pull_request trigger into doc-dev.walink.org")
    for branch in ("exp/platform-rs", "exp/platform-rs/**", "rs-default"):
        if branch not in events.get("push", []):
            problems.append(f"ci.yml: the push trigger lost {branch}")
    for number, line in enumerate(text.splitlines(), start=1):
        code = line.split("#")[0]
        if "pull_request_target" in code:
            problems.append(f"ci.yml:{number}: pull_request_target runs with secrets and a write token; a pull request from a fork brings code that would run there")
        if "secrets." in code:
            problems.append(f"ci.yml:{number}: a secret is not available to a pull request from a fork (and must not be): keep secrets in docker-publish.yml")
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
        if f.name == "ci.yml":
            problems += check_ci(text)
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


GOOD_CI = """
name: CI
on:
  push:
    branches:
      - exp/platform-rs
      - exp/platform-rs/**
      - rs-default
      - doc-dev.walink.org
  # a comment
  pull_request:
    branches:
      - doc-dev.walink.org
  schedule:
    - cron: "17 4 * * 1"
permissions:
  contents: read
jobs:
  plan:
    runs-on: x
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
    expect("a good ci.yml", check_ci(GOOD_CI), None)
    expect("no pull_request", check_ci(GOOD_CI.replace("  pull_request:\n    branches:\n      - doc-dev.walink.org\n", "")), "no pull_request trigger")
    expect("pull_request into another branch", check_ci(GOOD_CI.replace("  pull_request:\n    branches:\n      - doc-dev.walink.org\n", "  pull_request:\n    branches:\n      - rs-default\n")), "no pull_request trigger")
    expect("no push on the default branch", check_ci(GOOD_CI.replace("      - doc-dev.walink.org\n  # a comment", "  # a comment")), "no push trigger on doc-dev.walink.org")
    expect("rs-default dropped", check_ci(GOOD_CI.replace("      - rs-default\n", "")), "lost rs-default")
    expect("pull_request_target", check_ci(GOOD_CI.replace("  pull_request:", "  pull_request_target:")), "pull_request_target runs")
    expect("a secret", check_ci(GOOD_CI + "      - run: echo ${{ secrets.TOKEN }}\n"), "a secret is not available")
    expect("a commented secret is ignored", check_ci(GOOD_CI + "      # ${{ secrets.TOKEN }}\n"), None)
    for f in failures:
        print("SELF-TEST FAILED:", f)
    if not failures:
        print("self-test ok (19 cases)")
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
