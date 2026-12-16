"""Check the workflows' supply chain (INF-2, INF-4) and the triggers of ci.yml (R-04).

    python3 ci/check_workflow_pins.py [--root .]
    python3 ci/check_workflow_pins.py --self-test

* Every `uses:` of an action names a full commit SHA (40 hex digits), not a tag or a branch that can move, and a comment after it names the version (`# v4.4.0`). The job that
  holds the Docker Hub token and the one that gets the 1Password service account token run third-party actions: a retagged action would read them.
* A manual run of docker-publish.yml pushes only from the default branch or a version tag (the `if:` of the push job says so), and the deploy hook is read from the environment in
  the shell, not pasted into the script with `${{ }}`.

* docker-publish.yml is not started by a push to a branch: its `push:` trigger has no `branches:`, and it runs after CI through `workflow_run` (workflow CI, types completed, branch doc-dev.walink.org). Its `gate`
  job runs only when that CI run concluded `success`, was a `push`, and came from this repository, and every publish job needs `gate` and checks out the sha `gate` names (R-GATE).
  ci.yml has a `result` job that fails a push or pull request run when the plan or a required job did not succeed.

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
    problems += check_publish_gate(text)
    for number, line in enumerate(text.splitlines(), start=1):
        if "DEV_DEPLOY_HOOK" in line and "${{" in line and not line.lstrip().startswith("#"):
            problems.append(f"docker-publish.yml:{number}: the deploy hook is pasted into the script with ${{{{ }}}}; read it from the environment")
    if "timeout-minutes" not in text.split("Deploy-develop:", 1)[-1]:
        problems.append("docker-publish.yml: the deploy job has no timeout-minutes")
    return problems


def job_block(text: str, job: str) -> str:
    """The lines of one top-level job (two-space indent under `jobs:`), up to the next job."""
    lines = text.splitlines()
    out: list[str] = []
    inside = False
    for line in lines:
        if line.startswith(f"  {job}:"):
            inside = True
            continue
        if inside and re.match(r"  \S", line) and not line.startswith("  #"):
            break
        if inside:
            out.append(line)
    return "\n".join(out)


def check_publish_gate(text: str) -> list[str]:
    """The publish starts only after CI succeeded on the same commit (R-GATE)."""
    problems: list[str] = []
    events = trigger_branches(text)
    if events.get("push"):
        problems.append(f"docker-publish.yml: a push to {events['push']} starts the publish without waiting for CI; a push may only name tags, the default branch goes through workflow_run")
    if "workflow_run" not in events or "doc-dev.walink.org" not in events["workflow_run"]:
        problems.append("docker-publish.yml: no workflow_run trigger on the default branch (the publish must start from the completion of CI)")
    if not re.search(r"^    workflows:\s*\[\s*CI\s*\]\s*$", text, re.M) or not re.search(r"^    types:\s*\[\s*completed\s*\]\s*$", text, re.M):
        problems.append("docker-publish.yml: the workflow_run trigger is not `workflows: [CI]` with `types: [completed]`")
    gate = job_block(text, "gate")
    gate_if = " ".join(ln for ln in gate.splitlines() if ln.lstrip().startswith("if:"))
    for needle, why in (
        ("github.event.workflow_run.conclusion == 'success'", "CI concluded success"),
        ("github.event.workflow_run.event == 'push'", "the CI run was a push (not a pull request, a schedule or a partial manual run)"),
        ("github.event.workflow_run.head_repository.full_name == github.repository", "the CI run came from this repository (not a fork's pull request)"),
    ):
        if needle not in gate_if:
            problems.append(f"docker-publish.yml: the gate job does not require that {why} ({needle})")
    if "ci.yml/runs?head_sha=" not in gate or "status=success" not in gate:
        problems.append("docker-publish.yml: the gate job does not look up a successful CI run of the same commit for a tag or a manual run")
    push = job_block(text, "Push-Images")
    if not re.search(r"^    needs:\s*\[[^\]]*\bgate\b[^\]]*\]", push, re.M):
        problems.append("docker-publish.yml: Push-Images does not need the gate job")
    if "ref: ${{ needs.gate.outputs.sha }}" not in push:
        problems.append("docker-publish.yml: Push-Images does not check out the sha the gate names (a workflow_run would build the branch tip, not the commit CI tested)")
    if "GITHUB_SHA" in push or "CI_SHA_SHORT" in push:
        problems.append("docker-publish.yml: Push-Images tags with GITHUB_SHA / CI_SHA_SHORT, which for a workflow_run is the branch tip, not the commit CI tested")
    deploy = job_block(text, "Deploy-develop")
    if not re.search(r"^    needs:\s*\[[^\]]*\bgate\b[^\]]*\bPush-Images\b[^\]]*\]", deploy, re.M) or "needs.gate.outputs.tip == 'true'" not in deploy:
        problems.append("docker-publish.yml: the deploy job does not need the gate and Push-Images, or does not require the commit to be the branch tip")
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
    result = job_block(text, "result")
    if not result or "always()" not in result or "push|pull_request" not in result:
        problems.append("ci.yml: no `result` job that fails a push or pull request run when the plan or a required job did not succeed (the publish gate relies on it)")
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
on:
  push:
    tags:
      - "v*"
  workflow_run:
    workflows: [CI]
    types: [completed]
    branches:
      - doc-dev.walink.org
  workflow_dispatch:
jobs:
  gate:
    if: ${{ github.event_name != 'workflow_run' || (github.event.workflow_run.conclusion == 'success' && github.event.workflow_run.event == 'push' && github.event.workflow_run.head_repository.full_name == github.repository) }}
    steps:
      - run: gh api "repos/$REPO/actions/workflows/ci.yml/runs?head_sha=$sha&event=push&status=success"
  Push-Images:
    needs: [gate]
    if: ${{ (github.repository == 'x' || github.event_name == 'workflow_dispatch') && (github.event_name != 'workflow_dispatch' || github.ref_name == github.event.repository.default_branch || startsWith(github.ref, 'refs/tags/')) }}
    steps:
      - uses: actions/checkout@""" + GOOD_SHA + """ # v4.4.0
        with:
          ref: ${{ needs.gate.outputs.sha }}
  Deploy-develop:
    needs: [gate, Push-Images]
    if: ${{ needs.gate.outputs.tip == 'true' }}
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
  result:
    if: ${{ always() }}
    steps:
      - run: case "$EVENT" in push|pull_request) ;; *) exit 0;; esac
  plan:
    runs-on: x
"""


def self_test() -> int:
    failures: list[str] = []
    cases = 0

    def expect(label: str, problems: list[str], fragment: str | None) -> None:
        nonlocal cases
        cases += 1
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
    gate_cases = (
        ("a push to the default branch starts the publish", GOOD_PUBLISH.replace("  push:\n    tags:", "  push:\n    branches:\n      - doc-dev.walink.org\n    tags:"), "starts the publish without waiting for CI"),
        ("no workflow_run", GOOD_PUBLISH.replace("  workflow_run:\n    workflows: [CI]\n    types: [completed]\n    branches:\n      - doc-dev.walink.org\n", ""), "no workflow_run trigger"),
        ("workflow_run on another branch", GOOD_PUBLISH.replace("    branches:\n      - doc-dev.walink.org\n  workflow_dispatch", "    branches:\n      - rs-default\n  workflow_dispatch"), "no workflow_run trigger"),
        ("workflow_run of another workflow", GOOD_PUBLISH.replace("workflows: [CI]", "workflows: [Lint]"), "is not `workflows: [CI]`"),
        ("workflow_run on requested", GOOD_PUBLISH.replace("types: [completed]", "types: [requested]"), "`types: [completed]`"),
        ("the success condition is gone", GOOD_PUBLISH.replace("github.event.workflow_run.conclusion == 'success' && ", ""), "CI concluded success"),
        ("the push-event condition is gone", GOOD_PUBLISH.replace("github.event.workflow_run.event == 'push' && ", ""), "the CI run was a push"),
        ("the repository condition is gone", GOOD_PUBLISH.replace(" && github.event.workflow_run.head_repository.full_name == github.repository", ""), "came from this repository"),
        ("no lookup for a tag", GOOD_PUBLISH.replace("status=success", "status=completed"), "does not look up a successful CI run"),
        ("the push job does not need the gate", GOOD_PUBLISH.replace("    needs: [gate]\n", ""), "does not need the gate job"),
        ("no checkout of the gate's sha", GOOD_PUBLISH.replace("        with:\n          ref: ${{ needs.gate.outputs.sha }}\n", ""), "does not check out the sha the gate names"),
        ("a tag from GITHUB_SHA", GOOD_PUBLISH.replace("  Deploy-develop:", '      - run: echo "$REPO:$GITHUB_SHA"\n  Deploy-develop:'), "tags with GITHUB_SHA"),
        ("the deploy ignores the tip", GOOD_PUBLISH.replace("needs.gate.outputs.tip == 'true'", "true"), "does not need the gate and Push-Images"),
    )
    for label, doc, fragment in gate_cases:
        expect(label, check_publish(doc), fragment)
    expect("a good ci.yml", check_ci(GOOD_CI), None)
    expect("no result job", check_ci(GOOD_CI.replace("  result:\n    if: ${{ always() }}\n    steps:\n      - run: case \"$EVENT\" in push|pull_request) ;; *) exit 0;; esac\n", "")), "no `result` job")
    expect("a result job that checks nothing", check_ci(GOOD_CI.replace("push|pull_request", "push")), "no `result` job")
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
        print(f"self-test ok ({cases} cases)")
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
