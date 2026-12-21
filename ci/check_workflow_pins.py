"""Check the workflows' supply chain (INF-2, INF-4) and the triggers of ci.yml (R-04).

    python3 ci/check_workflow_pins.py [--root .]
    python3 ci/check_workflow_pins.py --self-test

* Every `uses:` of an action names a full commit SHA (40 hex digits), not a tag or a branch that can move, and a comment after it names the version (`# v4.4.0`). The job that
  holds the Docker Hub token and the one that gets the 1Password service account token run third-party actions: a retagged action would read them.
* A manual run of docker-publish.yml pushes only from the default branch or a version tag (the `if:` of the push job says so), and the deploy hook is read from the environment in
  the shell, not pasted into the script with `${{ }}`.

* docker-publish.yml is not started by a push to a branch: its `push:` trigger has no `branches:`, and it runs after CI through `workflow_run` (workflow CI, types completed, ANY branch:
  no `branches:` filter, as the Python platform published from every branch). Its `gate` job runs only when that CI run concluded `success`, was a `push`, came from this repository, and the
  repository is the upstream one, and every publish job needs `gate` and checks out the sha `gate` names (R-GATE). The tags are checked by running the real steps of the file (`check_publish_behaviour`):
  the commit tags and the slug tag always, `latest` always (a branch, a version tag and a manual run alike), the slug rule (lower case, runs of other characters to one `-`, at most 63 characters, a valid Docker tag for
  any branch name), and the deploy only for doc-dev.walink.org in the upstream repository. There is NO tip-of-branch check, on purpose (captain's decision, as in the Python platform): a re-run of
  an older commit that passed CI still moves the branch tag and `latest` and deploys, which is how an older build is restored (rollback).
  One publish per branch at a time, and the one that started last wins (captain's decision, as in the Python platform): `cancel-in-progress: true`, and the concurrency group, which is evaluated
  here for each kind of run (`check_publish_concurrency`), is the same for two publishes of one branch, differs between two branches, and is a group of its own for a run that will not
  publish (the CI run of a pull request, a failed CI run, a schedule), so such a run cancels nothing.
  ci.yml has a `result` job that fails a push or pull request run when the plan or a required job did not succeed.

* ci.yml runs on a push to any branch (`branches: ["**"]`, not a tag) and on a pull request into any branch (no `branches:`), and nothing in it uses `pull_request_target` or a secret: a pull request from a
  fork runs the code it brings, so it must not have a secret to read. (docker-publish.yml relies on ci.yml having run on the push: it does not re-run the tests.)
  It does not clone kitchen by hand: scripts/fetch-kitchen.sh does, and checks the pinned commit.
  Its concurrency is evaluated for each kind of run (`check_ci_concurrency`): a newer plain push cancels the older plain run of the same branch, a run with an end-to-end marker is not
  cancelled, and a weekly or manual run has a group of its own, so it does not cancel the push run the publish waits for and is not cancelled by a push.

* A `run:` written on one line that pipes one command into another names `shell: bash` in its step (both workflows). The default shell of a step is `bash -e {0}`, with no
  pipefail, so the step's status is that of the LAST command of the pipe: `check.sh 2>&1 | tee out.txt` stays green when the check fails. `shell: bash` is `bash -eo pipefail {0}`.
  (A `run: |` block is not judged here: the blocks of these files set `pipefail`, read `PIPESTATUS`, or end the pipe with the command whose status is the point.)

Standard library only; mypy --strict clean, no typing.Any.
"""

from __future__ import annotations

import os
import re
import subprocess
import sys
import tempfile
from pathlib import Path

USES = re.compile(r"^\s*(?:-\s+)?uses:\s*(\S+?)(?:@(\S+))?(?:\s+#\s*(.*))?\s*$")
SHA = re.compile(r"[0-9a-f]{40}")
VERSION_COMMENT = re.compile(r"v?\d+(\.\d+)*\S*")
SHA_A = "a" * 40
SHA_B = "b" * 40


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


RUN_LINE = re.compile(r"^(\s*)(- )?run:\s*(\S.*)$")


def has_pipe(command: str) -> bool:
    """True when the shell command pipes one command into another: a `|` outside quotes that is not part of `||`, `|&` aside."""
    bare = re.sub(r"'[^']*'|\"(?:[^\"\\]|\\.)*\"", "", command)
    return re.search(r"(?<!\|)\|(?!\|)", bare) is not None


def check_piped_runs(name: str, text: str) -> list[str]:
    """A one-line `run:` with a pipe needs `shell: bash` in its step (pipefail): without it the exit status of every command but the last is lost."""
    problems: list[str] = []
    lines = text.splitlines()
    for i, line in enumerate(lines):
        m = RUN_LINE.match(line)
        if m is None or m.group(3)[0] in "|>" or not has_pipe(m.group(3)):
            continue
        # the step: from its `- ` line (this one, or the nearest one above at the step's indent) to the next line indented no deeper than that
        keys = len(m.group(1)) + (2 if m.group(2) else 0)
        dash = " " * (keys - 2) + "- "
        first = i
        while first > 0 and not lines[first].startswith(dash):
            first -= 1
        last = i + 1
        while last < len(lines) and (not lines[last].strip() or lines[last].lstrip().startswith("#") or len(lines[last]) - len(lines[last].lstrip()) >= keys):
            last += 1
        step = [ln[keys:] if not ln.startswith(dash) else ln[len(dash):] for ln in lines[first:last]]
        if not any(re.fullmatch(r"shell:\s*bash\s*(#.*)?", ln) for ln in step):
            problems.append(f"{name}:{i + 1}: a one-line `run:` pipes into another command and its step does not name `shell: bash`: the default shell has no pipefail, so only the last command's exit status counts (a failed check piped into tee stays green)")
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
        problems.append(f"docker-publish.yml: a push to {events['push']} starts the publish without waiting for CI; a push may only name tags, a branch goes through workflow_run")
    if "workflow_run" not in events:
        problems.append("docker-publish.yml: no workflow_run trigger (the publish must start from the completion of CI)")
    elif events["workflow_run"]:
        problems.append(f"docker-publish.yml: the workflow_run trigger has a `branches:` filter {events['workflow_run']}; the CI run of any branch must start the publish")
    if not re.search(r"^    workflows:\s*\[\s*CI\s*\]\s*$", text, re.M) or not re.search(r"^    types:\s*\[\s*completed\s*\]\s*$", text, re.M):
        problems.append("docker-publish.yml: the workflow_run trigger is not `workflows: [CI]` with `types: [completed]`")
    problems += check_publish_concurrency(text)
    gate = job_block(text, "gate")
    gate_if = " ".join(ln for ln in gate.splitlines() if ln.lstrip().startswith("if:"))
    if "head_branch ==" in gate_if or "head_branch==" in gate_if:
        problems.append("docker-publish.yml: the gate job limits the CI run to one branch (head_branch); the CI run of any branch passes")
    for needle, why in (
        ("github.repository == 'linearcombination/DOC'", "the repository is the upstream one"),
        ("github.event.workflow_run.conclusion == 'success'", "CI concluded success"),
        ("github.event.workflow_run.event == 'push'", "the CI run was a push (not a pull request, a schedule or a partial manual run)"),
        ("github.event.workflow_run.head_repository.full_name == github.repository", "the CI run came from this repository (not a fork's pull request)"),
    ):
        if needle not in gate_if:
            problems.append(f"docker-publish.yml: the gate job does not require that {why} ({needle})")
    if "ci.yml/runs?head_sha=" not in gate or "status=success" not in gate or "event=push" not in gate:
        problems.append("docker-publish.yml: the gate job does not look up a successful push run of CI on the same commit for a tag or a manual run")
    if "github.event.workflow_run.head_branch" not in gate:
        problems.append("docker-publish.yml: the gate job does not read the branch from the CI run (github.event.workflow_run.head_branch); github.ref_name of a workflow_run is the default branch")
    push = job_block(text, "Push-Images")
    if not re.search(r"^    needs:\s*\[[^\]]*\bgate\b[^\]]*\]", push, re.M):
        problems.append("docker-publish.yml: Push-Images does not need the gate job")
    if "ref: ${{ needs.gate.outputs.sha }}" not in push:
        problems.append("docker-publish.yml: Push-Images does not check out the sha the gate names (a workflow_run would build the branch tip, not the commit CI tested)")
    if "GITHUB_SHA" in push or "CI_SHA_SHORT" in push:
        problems.append("docker-publish.yml: Push-Images tags with GITHUB_SHA / CI_SHA_SHORT, which for a workflow_run is the branch tip, not the commit CI tested")
    deploy = job_block(text, "Deploy-develop")
    if not re.search(r"^    needs:\s*\[[^\]]*\bgate\b[^\]]*\bPush-Images\b[^\]]*\]", deploy, re.M):
        problems.append("docker-publish.yml: the deploy job does not need the gate and Push-Images")
    if re.search(r"\btip\b", "\n".join(ln for ln in (deploy + push + gate).splitlines() if not ln.lstrip().startswith("#"))):
        problems.append("docker-publish.yml: a `tip` of the branch is checked again; a publish of an older commit that passed CI must still move the branch tag and latest and deploy (rollback by re-run)")
    if "needs.gate.outputs.branch == 'doc-dev.walink.org'" not in deploy or "github.ref_name" in "\n".join(ln for ln in deploy.splitlines() if not ln.lstrip().startswith("#")):
        problems.append("docker-publish.yml: the deploy job does not name the doc-dev.walink.org branch from the gate's output (github.ref_name of a workflow_run is the default branch, whatever was pushed)")
    if "CI_REF_NAME_SLUG" in push or "github-env-vars-action" in push:
        problems.append("docker-publish.yml: Push-Images tags with the slug of github.ref (for a workflow_run the default branch), not the branch that was pushed; use the gate's slug")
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


def trigger_keys(text: str) -> dict[str, set[str]]:
    """The keys directly under each event of the top-level `on:` (the same text scan as trigger_branches)."""
    events: dict[str, set[str]] = {}
    in_on = False
    event: str | None = None
    for line in text.splitlines():
        if not line.strip() or line.lstrip().startswith("#"):
            continue
        indent = len(line) - len(line.lstrip())
        if indent == 0:
            in_on = line.split("#")[0].strip() == "on:"
            event = None
            continue
        if not in_on:
            continue
        content = line.split("#")[0].strip()
        if indent == 2 and content.endswith(":"):
            event = content[:-1]
            events.setdefault(event, set())
        elif event is not None and indent == 4 and content.endswith(":"):
            events[event].add(content[:-1])
    return events


def check_ci(text: str) -> list[str]:
    problems: list[str] = []
    events = trigger_branches(text)
    keys = trigger_keys(text)
    if "**" not in events.get("push", []):
        problems.append('ci.yml: the push trigger is not `branches: ["**"]` (a push to any branch, not a tag, runs CI: docker-publish.yml publishes every branch and relies on it)')
    for key in sorted(keys.get("push", set()) & {"branches-ignore", "paths", "paths-ignore", "tags", "tags-ignore"}):
        problems.append(f"ci.yml: the push trigger has `{key}:`, which narrows the branches that run CI")
    if "pull_request" not in keys:
        problems.append("ci.yml: no pull_request trigger (a pull request into any branch runs CI)")
    else:
        for key in sorted(keys["pull_request"] & {"branches", "branches-ignore", "paths", "paths-ignore"}):
            problems.append(f"ci.yml: the pull_request trigger has `{key}:`; a pull request into any branch must run CI")
    for event in ("schedule", "workflow_dispatch"):
        if event not in keys:
            problems.append(f"ci.yml: the {event} trigger is gone")
    problems += check_ci_concurrency(text)
    result = job_block(text, "result")
    if not result or "always()" not in result or "push|pull_request" not in result:
        problems.append("ci.yml: no `result` job that fails a push or pull request run when the plan or a required job did not succeed (the publish gate relies on it)")
    for number, line in enumerate(text.splitlines(), start=1):
        code = line.split("#")[0]
        if "git clone" in code and "KITCHEN" in code:
            problems.append(f"ci.yml:{number}: kitchen is cloned by hand; run scripts/fetch-kitchen.sh, which stops when the tag is not at the pinned commit (as containers/core.Dockerfile does)")
        if "pull_request_target" in code:
            problems.append(f"ci.yml:{number}: pull_request_target runs with secrets and a write token; a pull request from a fork brings code that would run there")
        if "secrets." in code:
            problems.append(f"ci.yml:{number}: a secret is not available to a pull request from a fork (and must not be): keep secrets in docker-publish.yml")
    return problems


# a CI run for the concurrency rule: (its group, its cancel-in-progress)
Run = tuple[str, bool]
CI_RUN = {"github.event_name": "push", "github.ref": "refs/heads/doc-dev.walink.org", "github.sha": SHA_A, "github.run_id": "100", "github.event.head_commit.message": "fix a typo"}


def check_ci_concurrency(text: str) -> list[str]:
    """Which CI runs cancel which. A run cancels the run in progress of the SAME group, and only when its own cancel-in-progress is true; both are evaluated as GitHub would.
    The push run of a commit is what starts its publish (docker-publish.yml counts no other), so a schedule or a manual run, which has no head commit, must not share its group."""
    group, cancel = concurrency(text)
    if not group or not cancel:
        return ["ci.yml: no top-level concurrency group with a cancel-in-progress"]
    def of(change: dict[str, str]) -> Run:
        ctx = {**CI_RUN, **change}
        return render(group, ctx), truthy(eval_value(cancel, ctx)) if "${{" in cancel else cancel == "true"

    def cancels(newer: Run, older: Run) -> bool:
        return newer[0] == older[0] and newer[1]

    no_commit = {"github.event.head_commit.message": "", "github.run_id": "101"}
    try:
        plain = of({})
        marked = of({"github.event.head_commit.message": "run them [e2e-ui] [e2e-native]"})
        later_push = of({"github.sha": SHA_B, "github.run_id": "101", "github.event.head_commit.message": "another change"})
        later_marked = of({"github.sha": SHA_B, "github.run_id": "101", "github.event.head_commit.message": "more [e2e]"})
        weekly = of({**no_commit, "github.event_name": "schedule"})
        manual = of({**no_commit, "github.event_name": "workflow_dispatch"})
        manual_again = of({**no_commit, "github.event_name": "workflow_dispatch", "github.run_id": "102"})
        pull = of({**no_commit, "github.event_name": "pull_request", "github.ref": "refs/pull/7/merge"})
        pull_again = of({**no_commit, "github.event_name": "pull_request", "github.ref": "refs/pull/7/merge", "github.run_id": "102"})
        other_branch = of({"github.ref": "refs/heads/feature/x", "github.sha": SHA_B, "github.run_id": "101"})
    except (ValueError, IndexError) as e:
        return [f"ci.yml: the concurrency cannot be evaluated: {e}"]
    # (what goes wrong, the newer run, the older run in progress, want it cancelled)
    cases: tuple[tuple[str, Run, Run, bool], ...] = (
        ("a newer plain push does not cancel the older plain run of the same branch", later_push, plain, True),
        ("a newer push of a pull request does not cancel its older run", pull_again, pull, True),
        ("a push cancels a run with an end-to-end marker", later_push, marked, False),
        ("a push with a marker cancels a run with a marker", later_marked, marked, False),
        ("a push with a marker cancels the plain run of the same branch", later_marked, plain, False),
        ("a push to one branch cancels the run of another", other_branch, plain, False),
        ("the weekly run cancels the plain push run of the default branch (that commit is then not published or deployed)", weekly, plain, False),
        ("a manual run cancels the plain push run of its branch (that commit is then not published or deployed)", manual, plain, False),
        ("a plain push cancels the weekly run", later_push, weekly, False),
        ("a plain push cancels a manual run", later_push, manual, False),
        ("a manual run cancels a run with a marker", manual, marked, False),
        ("a manual run cancels another manual run", manual_again, manual, False),
        ("a manual run cancels the weekly run", manual_again, weekly, False),
        ("a pull request's run cancels the plain push run", pull, plain, False),
    )
    return [f"ci.yml: concurrency: {what} (groups {newer[0]!r} and {older[0]!r}, cancel-in-progress {newer[1]})" for what, newer, older, want in cases if cancels(newer, older) != want]


def step_run(text: str, step_id: str) -> str:
    """The script of the `run: |` of the step with `id: <step_id>` (the steps of this file are block-style YAML with the step keys at eight spaces), dedented."""
    lines = text.splitlines()
    start = next((i for i, ln in enumerate(lines) if ln == f"        id: {step_id}"), None)
    if start is None:
        return ""
    run = next((i for i in range(start, len(lines)) if lines[i] == "        run: |"), None)
    if run is None:
        return ""
    out: list[str] = []
    for ln in lines[run + 1 :]:
        if ln.strip() and not ln.startswith("          "):
            break
        out.append(ln[10:])
    return "\n".join(out)


def slug_snippet(gate_script: str) -> str:
    lines = gate_script.splitlines()
    try:
        first = next(i for i, ln in enumerate(lines) if ln.strip() == "# slug:begin")
        last = next(i for i, ln in enumerate(lines) if ln.strip() == "# slug:end")
    except StopIteration:
        return ""
    return "\n".join(lines[first + 1 : last])


DOCKER_TAG = re.compile(r"[A-Za-z0-9_][A-Za-z0-9_.-]{0,127}")

# (branch or tag name, its slug): the rule of the Python platform's slug action (lower case, other characters to `-`, no leading or trailing `-`, 63 characters at most)
SLUG_CASES: tuple[tuple[str, str], ...] = (
    ("doc-dev.walink.org", "doc-dev-walink-org"),
    ("doc.bibleineverylanguage.org", "doc-bibleineverylanguage-org"),
    ("feature/Add-Thing", "feature-add-thing"),
    ("Release.1.2.X", "release-1-2-x"),
    ("exp/platform-rs", "exp-platform-rs"),
    ("v1.2.3", "v1-2-3"),
    ("a" * 200, "a" * 63),
    ("a" * 62 + "/b", "a" * 62),
    ("-leading-dash", "leading-dash"),
    (".leading.dot", "leading-dot"),
    ("--x--", "x"),
    ("fix#42_\u00e9", "fix-42"),
    ("...", "ref"),
)


def run_bash(script: str, env: dict[str, str], extra_path: str | None = None) -> tuple[int, str]:
    full = {"PATH": os.environ.get("PATH", "/usr/bin:/bin"), "HOME": os.environ.get("HOME", "/"), **env}
    if extra_path is not None:
        full["PATH"] = f"{extra_path}:{full['PATH']}"
    proc = subprocess.run(["bash", "-c", script], env=full, capture_output=True, text=True, check=False)
    return proc.returncode, proc.stdout + proc.stderr


def check_slug(gate_script: str) -> list[str]:
    problems: list[str] = []
    snippet = slug_snippet(gate_script)
    if not snippet:
        return ["docker-publish.yml: the gate step has no `# slug:begin` ... `# slug:end` block (the rule that makes a branch name a Docker tag)"]
    for name, want in SLUG_CASES:
        code, out = run_bash('set -eu\nname="$NAME_IN"\n' + snippet + '\nprintf "%s" "$slug"', {"NAME_IN": name})
        if code != 0 or out != want:
            problems.append(f"docker-publish.yml: the slug of {name[:40]!r} is {out!r} (exit {code}), want {want!r}")
        elif DOCKER_TAG.fullmatch(out) is None:
            problems.append(f"docker-publish.yml: the slug {out!r} is not a valid Docker tag")
    return problems


def parse_output(path: Path) -> dict[str, str]:
    """`name=value` lines and `name<<EOF ... EOF` blocks of a GITHUB_OUTPUT file."""
    out: dict[str, str] = {}
    block: str | None = None
    body: list[str] = []
    for ln in path.read_text(encoding="utf-8").splitlines():
        if block is not None:
            if ln == "EOF":
                out[block] = "\n".join(body)
                block = None
            else:
                body.append(ln)
        elif "<<EOF" in ln:
            block, body = ln.split("<<", 1)[0], []
        elif "=" in ln:
            k, v = ln.split("=", 1)
            out[k] = v
    return out


FAKE_GH = """#!/bin/bash
echo "$*" >> "$FAKE_LOG"
case "$*" in
  *git/ref/heads*) [ "${FAKE_TIP:-}" = none ] && exit 1; echo "$FAKE_TIP" ;;
  *ci.yml/runs*) echo "${FAKE_FOUND:-0}" ;;
  *) exit 2 ;;
esac
"""

def run_gate(script: str, scenario: dict[str, str], tip: str, found: int) -> tuple[int, dict[str, str], str]:
    """Run the real gate step with a stub `gh` (no network): returns the exit code, the step outputs and the stub's log."""
    with tempfile.TemporaryDirectory() as tmp:
        d = Path(tmp)
        (d / "gh").write_text(FAKE_GH, encoding="utf-8")
        (d / "gh").chmod(0o755)
        out_file = d / "out"
        out_file.write_text("", encoding="utf-8")
        env = {
            "GH_TOKEN": "x", "REPO": "linearcombination/DOC", "RUN_SHA": "", "RUN_BRANCH": "", "REF_TYPE": "branch", "REF_NAME": "",
            "GITHUB_SHA": SHA_A, "GITHUB_OUTPUT": str(out_file), "FAKE_LOG": str(d / "log"), "FAKE_TIP": tip, "FAKE_FOUND": str(found),
        }
        env.update(scenario)
        code, text = run_bash(script, env, extra_path=str(d))
        log = (d / "log").read_text(encoding="utf-8") if (d / "log").exists() else ""
        return code, parse_output(out_file), log + text


def run_tags(script: str, kind: str, slug: str = "feature-x") -> list[str]:
    with tempfile.TemporaryDirectory() as tmp:
        out_file = Path(tmp) / "out"
        out_file.write_text("", encoding="utf-8")
        env = {"REPO": "wycliffeassociates/doc-rs-core", "KIND": kind, "SLUG": slug, "IS_FRONTEND": "false", "BUILD_SHA": SHA_A, "GITHUB_OUTPUT": str(out_file)}
        code, text = run_bash(script, env)
        if code != 0:
            return [f"exit {code}: {text}"]
        return parse_output(out_file).get("tags", "").splitlines()


Value = str | bool


def truthy(value: Value) -> bool:
    return value if isinstance(value, bool) else value != ""


def as_text(value: Value) -> str:
    return ("true" if value else "false") if isinstance(value, bool) else value


def eval_value(expr: str, ctx: dict[str, str]) -> Value:
    """The value of a GitHub expression, for the part of the language these workflows use: `||` and `&&` (which give back one of their operands, as GitHub's do), `!`, `==`, `!=`,
    parentheses, 'string' literals, `true` / `false`, context names (a name missing from ctx is the empty string, as a missing property is) and the functions `contains`, `startsWith`
    and `format`. Strings compare without regard to case, as in GitHub. Anything else is refused (ValueError), so a rule is not passed by an expression this cannot read."""
    body = expr.strip()
    if body.startswith("${{") and body.endswith("}}"):
        body = body[3:-2]
    tokens: list[str] = re.findall(r"\(|\)|,|&&|\|\||==|!=|!|'[^']*'|[A-Za-z_][A-Za-z0-9_.-]*", body)
    if "".join(tokens) != re.sub(r"\s+(?=(?:[^']*'[^']*')*[^']*$)", "", body):
        raise ValueError(f"unsupported expression: {body}")
    pos = 0

    def peek() -> str:
        return tokens[pos] if pos < len(tokens) else ""

    def take(want: str | None = None) -> str:
        nonlocal pos
        if pos >= len(tokens) or (want is not None and tokens[pos] != want):
            raise ValueError(f"unsupported expression: {body}")
        pos += 1
        return tokens[pos - 1]

    def call(name: str) -> Value:
        args: list[Value] = []
        take("(")
        while peek() != ")":
            args.append(either())
            if peek() == ",":
                take()
        take(")")
        texts = [as_text(a) for a in args]
        if name == "contains" and len(texts) == 2:
            return texts[1].lower() in texts[0].lower()
        if name == "startsWith" and len(texts) == 2:
            return texts[0].lower().startswith(texts[1].lower())
        if name == "format" and texts:
            return re.sub(r"\{(\d+)\}", lambda m: texts[1 + int(m.group(1))], texts[0])
        raise ValueError(f"unsupported function: {name}")

    def atom() -> Value:
        tok = take()
        if tok == "(":
            value = either()
            take(")")
            return value
        if tok == "!":
            return not truthy(atom())
        if tok.startswith("'"):
            return tok[1:-1]
        if tok in ("true", "false"):
            return tok == "true"
        if not re.match(r"[A-Za-z_]", tok):
            raise ValueError(f"unsupported expression: {body}")
        if peek() == "(":
            return call(tok)
        return ctx.get(tok, "")

    def compare() -> Value:
        left = atom()
        if peek() in ("==", "!="):
            op = take()
            right = atom()
            if isinstance(left, bool) != isinstance(right, bool):
                raise ValueError(f"a string compared with a boolean: {body}")
            same = left == right if isinstance(left, bool) or isinstance(right, bool) else left.lower() == right.lower()
            return same if op == "==" else not same
        return left

    def both() -> Value:
        value = compare()
        while peek() == "&&":
            take()
            right = compare()
            value = right if truthy(value) else value
        return value

    def either() -> Value:
        value = both()
        while peek() == "||":
            take()
            right = both()
            value = value if truthy(value) else right
        return value

    try:
        result = either()
    except IndexError as e:
        raise ValueError(f"unsupported expression: {body}") from e
    if pos != len(tokens):
        raise ValueError(f"unsupported expression: {body}")
    return result


def eval_if(expr: str, ctx: dict[str, str]) -> bool:
    """Evaluate the `if:` of a job (see eval_value)."""
    return truthy(eval_value(expr, ctx))


def render(template: str, ctx: dict[str, str]) -> str:
    """A workflow value with its `${{ }}` parts evaluated, as text."""
    return re.sub(r"\$\{\{(.*?)\}\}", lambda m: as_text(eval_value(m.group(1), ctx)), template)


def concurrency(text: str) -> tuple[str, str]:
    """(group, cancel-in-progress) of the workflow's own top-level `concurrency:` block, as written; empty when missing."""
    group = cancel = ""
    inside = False
    for line in text.splitlines():
        if line and not line.startswith((" ", "#")):
            inside = line.split("#")[0].strip() == "concurrency:"
        elif inside and line.startswith("  group:"):
            group = line.split(":", 1)[1].strip()
        elif inside and line.startswith("  cancel-in-progress:"):
            cancel = line.split(":", 1)[1].strip()
    return group, cancel


PUBLISH_RUN = {
    "github.workflow": "Docker", "github.event_name": "workflow_run", "github.repository": "linearcombination/DOC", "github.event.repository.default_branch": "doc-dev.walink.org",
    "github.ref": "refs/heads/doc-dev.walink.org", "github.ref_name": "doc-dev.walink.org", "github.sha": SHA_B, "github.run_id": "100",
    "github.event.workflow_run.conclusion": "success", "github.event.workflow_run.event": "push", "github.event.workflow_run.head_branch": "feature/x",
    "github.event.workflow_run.head_sha": SHA_A, "github.event.workflow_run.head_repository.full_name": "linearcombination/DOC",
}


def check_publish_concurrency(text: str) -> list[str]:
    """One publish per branch at a time, the one that started last wins (captain's decision, as in the Python platform's workflow: group `workflow`-`ref`, cancel-in-progress true).
    The group is evaluated, as GitHub would, for each kind of run: a run cancels the run in progress that has the SAME group, so what matters is which runs share one."""
    group, cancel = concurrency(text)
    if not group:
        return ["docker-publish.yml: no top-level concurrency group"]
    problems: list[str] = []
    if cancel != "true":
        problems.append(f"docker-publish.yml: the concurrency does not set `cancel-in-progress: true` (it is {cancel or 'missing'!r}); a newer publish of a branch must cancel the older one of the same branch, or two that overlap leave the branch tag naming images of two commits")

    def of(change: dict[str, str]) -> str:
        return render(group, {**PUBLISH_RUN, **change})

    manual = {"github.event_name": "workflow_dispatch", "github.event.workflow_run.conclusion": "", "github.event.workflow_run.event": "", "github.event.workflow_run.head_branch": "", "github.event.workflow_run.head_sha": "", "github.event.workflow_run.head_repository.full_name": ""}
    tag = {**manual, "github.event_name": "push", "github.ref": "refs/tags/v1.2.3", "github.ref_name": "v1.2.3"}
    other_branch = {**manual, "github.ref": "refs/heads/feature/x", "github.ref_name": "feature/x"}
    try:
        first = of({})
        dev = of({"github.event.workflow_run.head_branch": "doc-dev.walink.org"})
        # (what, the run, the run it is compared with, want the same group)
        cases: tuple[tuple[str, str, str, bool], ...] = (
            ("a newer publish of a branch (another commit, another run) is not in the group of the older one of that branch, so it does not cancel it", of({"github.event.workflow_run.head_sha": SHA_B, "github.run_id": "101"}), first, True),
            ("a re-run of the publish of an older commit of a branch is not in that branch's group", of({"github.event.workflow_run.head_sha": "c" * 40, "github.run_id": "99"}), first, True),
            ("the publish of one branch is in the group of another branch's, so one cancels the other", dev, first, False),
            ("the publish of the production branch is in the group of the default branch's", of({"github.event.workflow_run.head_branch": "doc.bibleineverylanguage.org"}), dev, False),
            ("a failed CI run of a branch is in the group of that branch's publish and would cancel it (the gate stops this run: it must cancel nothing)", of({"github.event.workflow_run.conclusion": "failure", "github.run_id": "101"}), first, False),
            ("a cancelled CI run of a branch is in the group of that branch's publish and would cancel it", of({"github.event.workflow_run.conclusion": "cancelled", "github.run_id": "101"}), first, False),
            ("the CI run of a pull request is in the group of the publish of the branch it comes from and would cancel it", of({"github.event.workflow_run.event": "pull_request", "github.run_id": "101"}), first, False),
            ("the CI run of the weekly schedule is in the group of the default branch's publish and would cancel it", of({"github.event.workflow_run.event": "schedule", "github.event.workflow_run.head_branch": "doc-dev.walink.org", "github.run_id": "101"}), dev, False),
            ("a manual CI run is in the group of the default branch's publish and would cancel it", of({"github.event.workflow_run.event": "workflow_dispatch", "github.event.workflow_run.head_branch": "doc-dev.walink.org", "github.run_id": "101"}), dev, False),
            ("the CI run of a fork's pull request is in the group of the publish of a branch of the same name and would cancel it", of({"github.event.workflow_run.head_repository.full_name": "someone/DOC", "github.event.workflow_run.head_branch": "doc-dev.walink.org", "github.run_id": "101"}), dev, False),
            ("two runs that the gate stops share a group", of({"github.event.workflow_run.conclusion": "failure", "github.run_id": "101"}), of({"github.event.workflow_run.conclusion": "failure", "github.run_id": "102"}), False),
            ("a manual publish of the default branch is not in the group of that branch's publish (it moves the same tags)", of(manual), dev, True),
            ("a manual run of another branch, which pushes nothing, is in the group of that branch's publish and would cancel it", of(other_branch), first, False),
            ("the publish of a version tag is in the group of a branch's", of(tag), dev, False),
            ("two publishes of one version tag are not in one group", of({**tag, "github.run_id": "101"}), of(tag), True),
            ("a manual publish of a version tag is not in the group of the push of that tag", of({**tag, "github.event_name": "workflow_dispatch"}), of(tag), True),
        )
    except (ValueError, IndexError) as e:
        return problems + [f"docker-publish.yml: the concurrency group cannot be evaluated: {e}"]
    for what, got, against, want_same in cases:
        if (got == against) != want_same:
            problems.append(f"docker-publish.yml: concurrency: {what} ({got!r} and {against!r})")
    return problems


def job_if(text: str, job: str) -> str:
    return " ".join(ln.split("if:", 1)[1].strip() for ln in job_block(text, job).splitlines() if ln.startswith("    if:"))


def check_publish_behaviour(text: str) -> list[str]:
    """Run what the file says: the gate's `if:`, the gate step, the tag step and the deploy `if:` (the same code the workflow runs; only `gh` is a stub)."""
    problems: list[str] = []
    gate_if = job_if(text, "gate")
    deploy_if = job_if(text, "Deploy-develop")
    gate_script = step_run(text, "ci")
    tags_script = step_run(text, "meta")
    if not gate_if or not deploy_if or not gate_script or not tags_script:
        return ["docker-publish.yml: the gate `if:`, the gate step (id ci), the tag step (id meta) or the deploy `if:` could not be found"]
    # the gate: which CI runs start a publish
    base = {
        "github.event_name": "workflow_run", "github.repository": "linearcombination/DOC", "github.event.repository.default_branch": "doc-dev.walink.org",
        "github.event.workflow_run.conclusion": "success", "github.event.workflow_run.event": "push", "github.event.workflow_run.head_branch": "feature/x",
        "github.event.workflow_run.head_repository.full_name": "linearcombination/DOC",
    }
    gate_cases: tuple[tuple[str, dict[str, str], bool], ...] = (
        ("the CI run of a feature branch", {}, True),
        ("the CI run of the default branch", {"github.event.workflow_run.head_branch": "doc-dev.walink.org"}, True),
        ("the CI run of the production branch", {"github.event.workflow_run.head_branch": "doc.bibleineverylanguage.org"}, True),
        ("the CI run of a branch with slashes", {"github.event.workflow_run.head_branch": "exp/platform-rs/a/b"}, True),
        ("a failed CI run", {"github.event.workflow_run.conclusion": "failure"}, False),
        ("a cancelled CI run", {"github.event.workflow_run.conclusion": "cancelled"}, False),
        ("a skipped CI run", {"github.event.workflow_run.conclusion": "skipped"}, False),
        ("the CI run of a pull request", {"github.event.workflow_run.event": "pull_request"}, False),
        ("the CI run of a schedule", {"github.event.workflow_run.event": "schedule"}, False),
        ("the CI run of a fork's pull request", {"github.event.workflow_run.head_repository.full_name": "someone/DOC"}, False),
        ("a run in a fork repository", {"github.repository": "linearcombination-ai/DOC", "github.event.workflow_run.head_repository.full_name": "linearcombination-ai/DOC"}, False),
        ("a tag push (checked by the step)", {"github.event_name": "push"}, True),
        ("a manual run (checked by the step)", {"github.event_name": "workflow_dispatch"}, True),
    )
    for label, change, want in gate_cases:
        try:
            got = eval_if(gate_if, {**base, **change})
        except ValueError as e:
            return [f"docker-publish.yml: the gate `if:` cannot be evaluated: {e}"]
        if got != want:
            problems.append(f"docker-publish.yml: the gate {'lets through' if got else 'stops'} {label}; want {'through' if want else 'stopped'}")
    # the gate step: the branch, its slug, the tip
    code, out, log = run_gate(gate_script, {"EVENT": "workflow_run", "RUN_SHA": SHA_A, "RUN_BRANCH": "Feature/X"}, SHA_A, 0)
    if code != 0 or (out.get("sha"), out.get("kind"), out.get("branch"), out.get("slug")) != (SHA_A, "branch", "Feature/X", "feature-x"):
        problems.append(f"docker-publish.yml: the gate step for a push of Feature/X gave {code} {out} (log: {log.strip()[:200]})")
    # an older commit (not the tip of anything: the stub's branch tip is another commit) still publishes: rollback by re-run
    code, out, _ = run_gate(gate_script, {"EVENT": "workflow_run", "RUN_SHA": SHA_A, "RUN_BRANCH": "doc-dev.walink.org"}, SHA_B, 0)
    if code != 0 or (out.get("sha"), out.get("kind"), out.get("branch")) != (SHA_A, "branch", "doc-dev.walink.org") or "tip" in out:
        problems.append(f"docker-publish.yml: the gate step does not let an older commit that passed CI through unchanged ({code} {out})")
    code, out, _ = run_gate(gate_script, {"EVENT": "push", "REF_TYPE": "tag", "REF_NAME": "v1.2.3"}, SHA_A, 1)
    if code != 0 or (out.get("kind"), out.get("branch"), out.get("slug")) != ("tag", "", "v1-2-3"):
        problems.append(f"docker-publish.yml: the gate step for a version tag gave {code} {out}")
    code, out, _ = run_gate(gate_script, {"EVENT": "push", "REF_TYPE": "tag", "REF_NAME": "v1.2.3"}, SHA_A, 0)
    if code == 0:
        problems.append("docker-publish.yml: the gate step lets a version tag through without a successful push run of CI on the commit")
    code, out, _ = run_gate(gate_script, {"EVENT": "workflow_dispatch", "REF_NAME": "doc-dev.walink.org"}, SHA_A, 0)
    if code == 0:
        problems.append("docker-publish.yml: the gate step lets a manual run through without a successful push run of CI on the commit")
    code, out, _ = run_gate(gate_script, {"EVENT": "workflow_dispatch", "REF_NAME": "doc-dev.walink.org"}, SHA_A, 1)
    if code != 0 or (out.get("kind"), out.get("branch")) != ("branch", "doc-dev.walink.org"):
        problems.append(f"docker-publish.yml: the gate step for a manual run of the default branch gave {code} {out}")
    # the tags
    repo = "wycliffeassociates/doc-rs-core"
    short = SHA_A[:8]
    tag_cases = (
        ("a branch push", "branch", [f"{repo}:{SHA_A}", f"{repo}:{short}", f"{repo}:feature-x", f"{repo}:latest"]),
        ("a branch push of an older commit (rollback by re-run)", "branch", [f"{repo}:{SHA_A}", f"{repo}:{short}", f"{repo}:feature-x", f"{repo}:latest"]),
        ("a version tag", "tag", [f"{repo}:{SHA_A}", f"{repo}:{short}", f"{repo}:feature-x", f"{repo}:latest"]),
        ("a manual run of a version tag", "tag", [f"{repo}:{SHA_A}", f"{repo}:{short}", f"{repo}:feature-x", f"{repo}:latest"]),
        ("a manual run of the default branch", "branch", [f"{repo}:{SHA_A}", f"{repo}:{short}", f"{repo}:feature-x", f"{repo}:latest"]),
    )
    for label, kind, want_tags in tag_cases:
        got_tags = run_tags(tags_script, kind)
        if got_tags != want_tags:
            problems.append(f"docker-publish.yml: the tags of {label} are {got_tags}, want {want_tags}")
    # the deploy: only doc-dev.walink.org in the upstream repository
    deploy_base = {"github.repository": "linearcombination/DOC", "needs.gate.outputs.branch": "doc-dev.walink.org"}
    deploy_cases: tuple[tuple[str, dict[str, str], bool], ...] = (
        ("a commit of doc-dev.walink.org (any, also an older one re-run for a rollback)", {}, True),
        ("a feature branch", {"needs.gate.outputs.branch": "feature/x"}, False),
        ("the production branch", {"needs.gate.outputs.branch": "doc.bibleineverylanguage.org"}, False),
        ("a version tag (no branch)", {"needs.gate.outputs.branch": ""}, False),
        ("the fork", {"github.repository": "linearcombination-ai/DOC"}, False),
    )
    for label, change, want in deploy_cases:
        try:
            got = eval_if(deploy_if, {**deploy_base, **change})
        except ValueError as e:
            return problems + [f"docker-publish.yml: the deploy `if:` cannot be evaluated: {e}"]
        if got != want:
            problems.append(f"docker-publish.yml: the deploy {'runs' if got else 'does not run'} for {label}; want {'run' if want else 'no run'}")
    problems += check_slug(gate_script)
    return problems


def check(root: Path) -> list[str]:
    problems: list[str] = []
    files = sorted((root / ".github" / "workflows").glob("*.yml"))
    if not files:
        return [f"no workflow under {root}/.github/workflows"]
    for f in files:
        text = f.read_text(encoding="utf-8")
        problems += check_pins(f.name, text)
        problems += check_piped_runs(f.name, text)
        if f.name == "docker-publish.yml":
            problems += check_publish(text)
            problems += check_publish_behaviour(text)
        if f.name == "ci.yml":
            problems += check_ci(text)
    return problems


GOOD_SHA = "11d5960a326750d5838078e36cf38b85af677262"
GOOD_GROUP = """  group: ${{ github.workflow }}-${{ github.event_name == 'workflow_run' && (github.event.workflow_run.conclusion == 'success' && github.event.workflow_run.event == 'push' && github.event.workflow_run.head_repository.full_name == github.repository && github.repository == 'linearcombination/DOC' && format('ref-{0}', github.event.workflow_run.head_branch) || format('none-{0}', github.run_id)) || (github.event_name == 'push' || github.ref_name == github.event.repository.default_branch || startsWith(github.ref, 'refs/tags/')) && format('ref-{0}', github.ref_name) || format('none-{0}', github.run_id) }}
  cancel-in-progress: true
"""
GOOD_PUBLISH = """
on:
  push:
    tags:
      - "v*"
  workflow_run:
    workflows: [CI]
    types: [completed]
  workflow_dispatch:
concurrency:
""" + GOOD_GROUP + """jobs:
  gate:
    if: ${{ github.event_name != 'workflow_run' || (github.event.workflow_run.conclusion == 'success' && github.event.workflow_run.event == 'push' && github.event.workflow_run.head_repository.full_name == github.repository && github.repository == 'linearcombination/DOC') }}
    steps:
      - run: gh api "repos/$REPO/actions/workflows/ci.yml/runs?head_sha=$sha&event=push&status=success" "$RUN_BRANCH" ${{ github.event.workflow_run.head_branch }}
  Push-Images:
    needs: [gate]
    if: ${{ (github.repository == 'x' || github.event_name == 'workflow_dispatch') && (github.event_name != 'workflow_dispatch' || github.ref_name == github.event.repository.default_branch || startsWith(github.ref, 'refs/tags/')) }}
    steps:
      - uses: actions/checkout@""" + GOOD_SHA + """ # v4.4.0
        with:
          ref: ${{ needs.gate.outputs.sha }}
  Deploy-develop:
    needs: [gate, Push-Images]
    if: ${{ github.repository == 'linearcombination/DOC' && needs.gate.outputs.branch == 'doc-dev.walink.org' }}
    timeout-minutes: 10
    steps:
      - run: curl --fail -- "$DEV_DEPLOY_HOOK"
"""


GOOD_CI = """
name: CI
on:
  push:
    branches:
      - "**"
  # a comment
  pull_request:
  schedule:
    - cron: "17 4 * * 1"
  workflow_dispatch:
concurrency:
  group: ci-${{ github.ref }}-${{ (github.event_name == 'schedule' || github.event_name == 'workflow_dispatch') && format('{0}-{1}', github.event_name, github.run_id) || (contains(github.event.head_commit.message, '[e2e') || contains(github.event.head_commit.message, '[bench]') || contains(github.event.head_commit.message, '[verse]')) && github.sha || 'plain' }}
  cancel-in-progress: ${{ github.event_name != 'schedule' && github.event_name != 'workflow_dispatch' && !(contains(github.event.head_commit.message, '[e2e') || contains(github.event.head_commit.message, '[bench]') || contains(github.event.head_commit.message, '[verse]')) }}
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


def real_publish() -> str:
    return (Path(__file__).resolve().parent.parent / ".github" / "workflows" / "docker-publish.yml").read_text(encoding="utf-8")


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
    piped = "    steps:\n      - name: a check\n        if: always()\n        run: bash ci/check.sh 2>&1 | tee out.txt\n      - name: next\n        shell: bash\n        run: true\n"
    expect("a one-line run piped into tee, no shell", check_piped_runs("w.yml", piped), "w.yml:4: a one-line `run:` pipes into another command")
    expect("the shell of the NEXT step does not count", check_piped_runs("w.yml", piped.replace("        if: always()\n", "")), "w.yml:3: a one-line `run:`")
    expect("a one-line run piped into tee, shell: bash after it", check_piped_runs("w.yml", piped.replace("tee out.txt\n", "tee out.txt\n        shell: bash\n")), None)
    expect("a one-line run piped into tee, shell: bash before it", check_piped_runs("w.yml", piped.replace("        if: always()\n", "        shell: bash # pipefail\n")), None)
    expect("another shell has no pipefail", check_piped_runs("w.yml", piped.replace("        if: always()\n", "        shell: sh\n")), "does not name `shell: bash`")
    expect("a run that starts its step", check_piped_runs("w.yml", "    steps:\n      - run: make test | tail -5\n      - shell: bash\n        run: true\n"), "w.yml:2: a one-line `run:`")
    expect("a run that starts its step, with the shell", check_piped_runs("w.yml", "    steps:\n      - run: make test | tail -5\n        shell: bash\n"), None)
    expect("an or is not a pipe", check_piped_runs("w.yml", "      - run: test -e x || echo 'a | b' \"c | d\"\n"), None)
    expect("a pipe after an or", check_piped_runs("w.yml", "      - run: test -e x || make | tail\n"), "a one-line `run:`")
    expect("a block is not judged", check_piped_runs("w.yml", "      - run: |\n          make | tail\n"), None)
    expect("the hook is pasted", check_publish(GOOD_PUBLISH.replace('"$DEV_DEPLOY_HOOK"', "${{ env.DEV_DEPLOY_HOOK }}")), "pasted into the script")
    expect("no timeout", check_publish(GOOD_PUBLISH.replace("    timeout-minutes: 10\n", "")), "no timeout-minutes")
    gate_cases = (
        ("a push to a branch starts the publish", GOOD_PUBLISH.replace("  push:\n    tags:", "  push:\n    branches:\n      - doc-dev.walink.org\n    tags:"), "starts the publish without waiting for CI"),
        ("no workflow_run", GOOD_PUBLISH.replace("  workflow_run:\n    workflows: [CI]\n    types: [completed]\n", ""), "no workflow_run trigger"),
        ("workflow_run on one branch only", GOOD_PUBLISH.replace("    types: [completed]\n", "    types: [completed]\n    branches:\n      - doc-dev.walink.org\n"), "has a `branches:` filter"),
        ("workflow_run of another workflow", GOOD_PUBLISH.replace("workflows: [CI]", "workflows: [Lint]"), "is not `workflows: [CI]`"),
        ("workflow_run on requested", GOOD_PUBLISH.replace("types: [completed]", "types: [requested]"), "`types: [completed]`"),
        ("the gate is limited to the default branch", GOOD_PUBLISH.replace("github.event.workflow_run.conclusion == 'success' &&", "github.event.workflow_run.head_branch == github.event.repository.default_branch && github.event.workflow_run.conclusion == 'success' &&"), "limits the CI run to one branch"),
        ("the success condition is gone", GOOD_PUBLISH.replace("github.event.workflow_run.conclusion == 'success' && ", ""), "CI concluded success"),
        ("the push-event condition is gone", GOOD_PUBLISH.replace("github.event.workflow_run.event == 'push' && ", ""), "the CI run was a push"),
        ("the repository condition is gone", GOOD_PUBLISH.replace(" && github.event.workflow_run.head_repository.full_name == github.repository", ""), "came from this repository"),
        ("the upstream condition is gone", GOOD_PUBLISH.replace(" && github.repository == 'linearcombination/DOC') }}", ") }}"), "the repository is the upstream one"),
        ("no lookup for a tag", GOOD_PUBLISH.replace("status=success", "status=completed"), "does not look up a successful push run"),
        ("the gate does not read the branch from the run", GOOD_PUBLISH.replace("github.event.workflow_run.head_branch }}", "github.ref_name }}"), "does not read the branch from the CI run"),
        ("the concurrency group is the commit (the earlier rule)", GOOD_PUBLISH.replace(GOOD_GROUP, "  group: ${{ github.workflow }}-${{ github.event.workflow_run.head_sha || github.sha }}\n  cancel-in-progress: true\n"), "a newer publish of a branch (another commit, another run) is not in the group"),
        ("the concurrency group is the ref", GOOD_PUBLISH.replace(GOOD_GROUP, "  group: ${{ github.workflow }}-${{ github.ref }}\n  cancel-in-progress: true\n"), "the publish of one branch is in the group of another branch's"),
        ("the concurrency group is the branch of every CI run", GOOD_PUBLISH.replace(GOOD_GROUP, "  group: ${{ github.workflow }}-${{ github.event.workflow_run.head_branch || github.ref_name }}\n  cancel-in-progress: true\n"), "the CI run of a pull request is in the group of the publish"),
        ("a failed CI run is grouped with the branch", GOOD_PUBLISH.replace("github.event_name == 'workflow_run' && (github.event.workflow_run.conclusion == 'success' && ", "github.event_name == 'workflow_run' && ("), "a failed CI run of a branch is in the group"),
        ("a schedule's CI run is grouped with the branch", GOOD_PUBLISH.replace("(github.event.workflow_run.conclusion == 'success' && github.event.workflow_run.event == 'push' && ", "(github.event.workflow_run.conclusion == 'success' && "), "the CI run of the weekly schedule is in the group"),
        ("a fork's pull request is grouped with the branch", GOOD_PUBLISH.replace("(github.event.workflow_run.conclusion == 'success' && github.event.workflow_run.event == 'push' && github.event.workflow_run.head_repository.full_name == github.repository && ", "(github.event.workflow_run.conclusion == 'success' && "), "the CI run of a fork's pull request is in the group"),
        ("the runs the gate stops share one group", GOOD_PUBLISH.replace("format('none-{0}', github.run_id)) ||", "'none') ||"), "two runs that the gate stops share a group"),
        ("a manual run of any branch is grouped with that branch", GOOD_PUBLISH.replace("(github.event_name == 'push' || github.ref_name == github.event.repository.default_branch || startsWith(github.ref, 'refs/tags/')) && format('ref-{0}', github.ref_name)", "format('ref-{0}', github.ref_name)"), "a manual run of another branch, which pushes nothing, is in the group"),
        ("a manual run is grouped by its full ref", GOOD_PUBLISH.replace("format('ref-{0}', github.ref_name)", "format('ref-{0}', github.ref)"), "a manual publish of the default branch is not in the group"),
        ("no publish cancels another (the earlier rule)", GOOD_PUBLISH.replace("cancel-in-progress: true", "cancel-in-progress: false"), "does not set `cancel-in-progress: true`"),
        ("no cancel setting", GOOD_PUBLISH.replace("  cancel-in-progress: true\n", ""), "does not set `cancel-in-progress: true`"),
        ("no concurrency group", GOOD_PUBLISH.replace(GOOD_GROUP, ""), "no top-level concurrency group"),
        ("a group this check cannot read", GOOD_PUBLISH.replace(GOOD_GROUP, "  group: ${{ github.workflow }}-${{ toJSON(github.event) }}\n  cancel-in-progress: true\n"), "the concurrency group cannot be evaluated"),
        ("the push job does not need the gate", GOOD_PUBLISH.replace("    needs: [gate]\n", ""), "does not need the gate job"),
        ("no checkout of the gate's sha", GOOD_PUBLISH.replace("        with:\n          ref: ${{ needs.gate.outputs.sha }}\n", ""), "does not check out the sha the gate names"),
        ("a tag from GITHUB_SHA", GOOD_PUBLISH.replace("  Deploy-develop:", '      - run: echo "$REPO:$GITHUB_SHA"\n  Deploy-develop:'), "tags with GITHUB_SHA"),
        ("the slug of github.ref", GOOD_PUBLISH.replace("  Deploy-develop:", '      - run: echo "$REPO:$CI_REF_NAME_SLUG"\n  Deploy-develop:'), "slug of github.ref"),
        ("the deploy does not need the push", GOOD_PUBLISH.replace("needs: [gate, Push-Images]", "needs: [gate]"), "does not need the gate and Push-Images"),
        ("the deploy for any branch", GOOD_PUBLISH.replace("needs.gate.outputs.branch == 'doc-dev.walink.org'", "true"), "does not name the doc-dev.walink.org branch"),
        ("the deploy by github.ref_name", GOOD_PUBLISH.replace("needs.gate.outputs.branch == 'doc-dev.walink.org'", "needs.gate.outputs.branch == 'doc-dev.walink.org' && github.ref_name == 'doc-dev.walink.org'"), "does not name the doc-dev.walink.org branch"),
        ("a tip check returns", GOOD_PUBLISH.replace("    timeout-minutes: 10\n", "    timeout-minutes: 10\n    # x\n").replace("'doc-dev.walink.org' }}", "'doc-dev.walink.org' && needs.gate.outputs.tip == 'true' }}"), "a `tip` of the branch is checked again"),
    )
    for label, doc, fragment in gate_cases:
        expect(label, check_publish(doc), fragment)
    # the real file: what it does, run (the gate `if:`, the gate step with a stub `gh`, the tag step, the deploy `if:`, the slug rule)
    real = real_publish()
    expect("the real docker-publish.yml, structure", check_publish(real) + check_pins("docker-publish.yml", real), None)
    expect("the real docker-publish.yml, behaviour", check_publish_behaviour(real), None)
    expect("the real docker-publish.yml with cancel-in-progress false", check_publish(real.replace("\n  cancel-in-progress: true\n", "\n  cancel-in-progress: false\n")), "does not set `cancel-in-progress: true`")
    expect("the real docker-publish.yml grouped by the commit", check_publish(real.replace("format('ref-{0}', github.event.workflow_run.head_branch)", "format('ref-{0}', github.event.workflow_run.head_sha)")), "a newer publish of a branch (another commit, another run) is not in the group")
    mutations = (
        ("a failed CI run passes the gate", ("|| (github.event.workflow_run.conclusion == 'success' && ", "|| ("), "the gate lets through a failed CI run"),
        ("a pull request CI run passes the gate", ("github.event.workflow_run.event == 'push' && github.event.workflow_run.head_repository.full_name == github.repository && github.repository == 'linearcombination/DOC') }}", "github.event.workflow_run.head_repository.full_name == github.repository && github.repository == 'linearcombination/DOC') }}"), "the gate lets through the CI run of a pull request"),
        ("a fork's run passes the gate", (" && github.event.workflow_run.head_repository.full_name == github.repository && github.repository == 'linearcombination/DOC') }}", " && github.repository == 'linearcombination/DOC') }}"), "the gate lets through the CI run of a fork's pull request"),
        ("the fork repository passes the gate", (" && github.repository == 'linearcombination/DOC') }}", ") }}"), "the gate lets through a run in a fork repository"),
        ("the gate is limited to the default branch", ("|| (github.event.workflow_run.conclusion == 'success' &&", "|| (github.event.workflow_run.head_branch == github.event.repository.default_branch && github.event.workflow_run.conclusion == 'success' &&"), "the gate stops the CI run of a feature branch"),
        ("no latest for a version tag", ('            echo "$REPO:latest"\n', '            if [ "$KIND" = branch ]; then echo "$REPO:latest"; fi\n'), "the tags of a version tag"),
        ("no latest at all", ('            echo "$REPO:latest"\n', ""), "the tags of a branch push"),
        ("no branch tag", ('            echo "$REPO:$SLUG"\n', ""), "the tags of a branch push"),
        ("the deploy for every branch", ("needs.gate.outputs.branch == 'doc-dev.walink.org'", "needs.gate.outputs.branch != ''"), "the deploy runs for a feature branch"),
        ("the deploy in the fork", ("github.repository == 'linearcombination/DOC' && needs.gate.outputs.branch", "needs.gate.outputs.branch"), "the deploy runs for the fork"),
        ("the slug keeps upper case", ("LC_ALL=C tr '[:upper:]' '[:lower:]' | ", ""), "the slug of"),
        ("the slug keeps a leading dash", ("s/^-+//; ", ""), "the slug of"),
        ("the slug is not truncated", ("cut -c1-63 | ", ""), "the slug of"),
        ("a tag without CI passes", ('[ "$found" -ge 1 ] ||', "true ||"), "without a successful push run of CI"),
    )
    for label, (old, new), fragment in mutations:
        if real.count(old) != 1:
            failures.append(f"{label}: the mutation text is not in docker-publish.yml exactly once")
            continue
        expect(label, check_publish_behaviour(real.replace(old, new)), fragment)
    expect("a good ci.yml", check_ci(GOOD_CI), None)
    real_ci = (Path(__file__).resolve().parent.parent / ".github" / "workflows" / "ci.yml").read_text(encoding="utf-8")
    expect("the real ci.yml", check_ci(real_ci) + check_piped_runs("ci.yml", real_ci), None)
    gateway_step = "        shell: bash\n        run: bash ci/check_gateway_review_refuse.sh 2>&1 | tee ci-out/gateway-review-refuse.txt\n"
    if real_ci.count(gateway_step) != 1:
        failures.append("the gateway refusal step of ci.yml is not `shell: bash` followed by the piped run, exactly once")
    expect("the gateway refusal check of the real ci.yml without its shell", check_piped_runs("ci.yml", real_ci.replace(gateway_step, gateway_step.split("\n", 1)[1])), "a one-line `run:` pipes into another command")
    expect("no result job", check_ci(GOOD_CI.replace("  result:\n    if: ${{ always() }}\n    steps:\n      - run: case \"$EVENT\" in push|pull_request) ;; *) exit 0;; esac\n", "")), "no `result` job")
    expect("a result job that checks nothing", check_ci(GOOD_CI.replace("push|pull_request", "push")), "no `result` job")
    expect("no pull_request", check_ci(GOOD_CI.replace("  pull_request:\n", "")), "no pull_request trigger")
    expect("pull_request into named branches", check_ci(GOOD_CI.replace("  pull_request:\n", "  pull_request:\n    branches:\n      - doc-dev.walink.org\n")), "the pull_request trigger has `branches:`")
    expect("push on named branches", check_ci(GOOD_CI.replace('      - "**"\n', "      - rs-default\n      - doc-dev.walink.org\n")), "not `branches:")
    expect("no push branches", check_ci(GOOD_CI.replace('    branches:\n      - "**"\n', "")), "not `branches:")
    expect("push ignores a branch", check_ci(GOOD_CI.replace('      - "**"\n', '      - "**"\n    branches-ignore:\n      - x\n')), "narrows the branches")
    expect("push is limited by paths", check_ci(GOOD_CI.replace('      - "**"\n', '      - "**"\n    paths:\n      - x\n')), "narrows the branches")
    expect("no schedule", check_ci(GOOD_CI.replace('  schedule:\n    - cron: "17 4 * * 1"\n', "")), "the schedule trigger is gone")
    expect("no workflow_dispatch", check_ci(GOOD_CI.replace("  workflow_dispatch:\n", "")), "the workflow_dispatch trigger is gone")
    expect("pull_request_target", check_ci(GOOD_CI.replace("  pull_request:", "  pull_request_target:")), "pull_request_target runs")
    expect("a secret", check_ci(GOOD_CI + "      - run: echo ${{ secrets.TOKEN }}\n"), "a secret is not available")
    expect("kitchen cloned without the commit check", check_ci(GOOD_CI + '      - run: git clone --depth 1 --branch "$KITCHEN_REF" "$KITCHEN_REPO" _exp/kitchen\n'), "kitchen is cloned by hand")
    expect("kitchen fetched by the script", check_ci(GOOD_CI + "      - run: bash scripts/fetch-kitchen.sh\n"), None)
    expect("a commented secret is ignored", check_ci(GOOD_CI + "      # ${{ secrets.TOKEN }}\n"), None)
    own_group = "(github.event_name == 'schedule' || github.event_name == 'workflow_dispatch') && format('{0}-{1}', github.event_name, github.run_id) || "
    own_cancel = "github.event_name != 'schedule' && github.event_name != 'workflow_dispatch' && "
    shared = GOOD_CI.replace(own_group, "").replace(own_cancel, "")
    cancel_line = next(ln for ln in GOOD_CI.splitlines() if ln.startswith("  cancel-in-progress:"))
    ci_cases = (
        ("a weekly or manual run shares the plain group (the earlier rule)", shared, "the weekly run cancels the plain push run"),
        ("a weekly or manual run shares the plain group: the manual run", shared, "a manual run cancels the plain push run"),
        ("a weekly or manual run shares the plain group: cancelled by a push", shared, "a plain push cancels a manual run"),
        ("only the weekly run has its own group", GOOD_CI.replace("(github.event_name == 'schedule' || github.event_name == 'workflow_dispatch') && format", "github.event_name == 'schedule' && format"), "a plain push cancels a manual run"),
        ("the manual runs share one group and cancel", GOOD_CI.replace("format('{0}-{1}', github.event_name, github.run_id)", "'manual'").replace(own_cancel, ""), "a manual run cancels another manual run"),
        ("nothing is cancelled", GOOD_CI.replace(cancel_line, "  cancel-in-progress: false"), "a newer plain push does not cancel the older plain run"),
        ("everything in a group is cancelled", GOOD_CI.replace(cancel_line, "  cancel-in-progress: true").replace("&& github.sha || 'plain'", "&& 'marked' || 'plain'"), "a push with a marker cancels a run with a marker"),
        ("the group has no ref", GOOD_CI.replace("group: ci-${{ github.ref }}-", "group: ci-"), "a push to one branch cancels the run of another"),
        ("no concurrency", GOOD_CI.replace("concurrency:\n", "strategy:\n"), "no top-level concurrency group"),
        ("a concurrency this check cannot read", GOOD_CI.replace("github.sha || 'plain'", "hashFiles('x') || 'plain'"), "the concurrency cannot be evaluated"),
    )
    for label, doc, fragment in ci_cases:
        expect(label, check_ci(doc), fragment)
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
        print(f"ok: every action of {len(list((root / '.github' / 'workflows').glob('*.yml')))} workflows is pinned by commit SHA, a one-line piped run names shell: bash, the publish workflow limits a manual run and its gate, tags, deploy and concurrency behave as documented, and the concurrency of ci.yml does")
    return 1 if problems else 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv))
