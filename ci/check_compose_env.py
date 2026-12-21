"""Check that docker-compose.yml passes on every variable the RUNBOOK's devops table promises.

    python3 ci/check_compose_env.py [--runbook docs/RUNBOOK.md] [--compose docker-compose.yml] [--env-example .env.example]
    python3 ci/check_compose_env.py --self-test

Compose hands a container only the names listed under its `environment:`, so a name that devops sets on the host but that nobody listed never arrives and the
code's default is used without a word. The table "For devops" in section 2 of the RUNBOOK is the list devops is told about; this script reads it and fails when:

* a name in a row marked `container` is not a key of an `environment:` block of some service, nor interpolated (`${NAME`) in the value of one (the page's
  `PUBLIC_SOURCE_FIX_HINT: ${DOC_SOURCE_FIX_HINT:-neutral}` is how DOC_SOURCE_FIX_HINT arrives);
* a name in a row marked `compose` (the image tag, the published ports, the memory and CPU limits: compose's own settings) is not interpolated anywhere in the file;
* a name in a row marked `image` (the footer's version and date: baked into the image at build time, no compose setting) is passed on anywhere in the `environment:` blocks;
* a row is not marked, or the table is missing or empty.

It also keeps four rules of the compose file itself that devops depends on (each one a way the old flow broke without a sound):

* the image tag is `DOC_RS_TAG`, else `IMAGE_TAG` (the old product's name), on every `image:` of this project;
* `DOC_JOBD_REDIS_URL` is the only queue-store setting (default: the bundled Valkey); `CELERY_BROKER_URL` is not read by compose;
* the footer's `PUBLIC_DOC_VERSION` and `PUBLIC_DOC_BUILD_TIMESTAMP` are in no service's `environment:`, so the commit and date baked into the image are what a container has
  (a `${...:-default}`, even an empty default, replaces them; a bare name passes "delete this variable" to Docker when the host has none: found by CI run 48419190039);
* `DOC_L10N_APPROVAL` defaults to `required` in the compose file (approved text only, as the code does and as a production deployment needs), and the demo overlay
  `docker-compose.demo.yml` is what sets `draft`, for the three services that read it (INF-8);
* review mode's two settings are passed to the api with the defaults of the product (`DOC_REVIEW_MODE` `on`, `DOC_REVIEW_DENY_HOSTS` `doc.bibleineverylanguage.org`: on everywhere except the
  production host, so a reviewer needs no setting), each has a row in the devops table, and `.env.example` shows each on a line of its own, commented out; `DOC_REVIEW_HOSTS` (the old
  allow list) is not passed or documented any more, and the review overlay `docker-compose.review.yml` (redundant once the mode is on by default) does not exist;
* the queue store's password needs no setting: no `${DOC_REDIS_PASSWORD:?...}` or default password in the file; the one-shot `redis-secret-init` service (pinned image, takes the optional
  `DOC_REDIS_PASSWORD` and `DOC_REDIS_PASSWORD_FILE`) is the only writer of the `redis-secret` volume; Valkey, the api and the workers mount it read-only and wait for the step to complete; the
  services get `DOC_REDIS_PASSWORD_FILE` (not the password itself), the Valkey command line and environment hold no password, its health check reads the file, no port is published, and
  `containers/valkey.conf` keeps protected-mode and the bind, holds no password and includes the file the step writes;
* the settings the code reads but compose once did not pass (`EMAIL_SEND_SUBJECT` to both workers, the other four and `DOC_REDIS_USERNAME` to the api and both workers) are passed on,
  and `DOC_REDIS_USERNAME` is blank by default (`${DOC_REDIS_USERNAME:-}`: a blank value counts as unset, so the bundled Valkey's default user is used).

And it keeps `.env.example` safe to copy to `.env` (`check_env_example`). Compose's `.env` reader takes one `NAME=value` per line: the value runs to the end of the line, and only
whitespace followed by `#` starts a comment, so a line with several pairs sets one wrong value and leaves the other names unset. Each line (a commented-out setting `# NAME=value` counts)
fails when it holds more than one `NAME=` pair, when its value has trailing text that is not a whitespace-then-`#` comment, when a name appears twice, or when a name is not one the
RUNBOOK's devops table, docker-compose.yml or `OUTSIDE_NAMES` knows.

Standard library plus PyYAML; mypy --strict clean, no typing.Any.
"""

from __future__ import annotations

import re
import sys
from pathlib import Path

import yaml

HEADING = "### For devops: the variables a deployment supplies"
NAME = re.compile(r"`([A-Z][A-Z0-9_]*)`")
INTERPOLATED = re.compile(r"\$\{([A-Z][A-Z0-9_]*)")
FRONTENDS = ("frontend", "frontend-passages", "frontend-stet")
VERSION_NAMES = ("PUBLIC_DOC_VERSION", "PUBLIC_DOC_BUILD_TIMESTAMP")
WORKERS = ("worker", "worker-apps")
REVIEW_NAMES = ("DOC_REVIEW_MODE", "DOC_REVIEW_DENY_HOSTS")
REVIEW_DEFAULTS = (("DOC_REVIEW_MODE", "on"), ("DOC_REVIEW_DENY_HOSTS", "doc.bibleineverylanguage.org"))
REMOVED_REVIEW_NAME = "DOC_REVIEW_HOSTS"
# names `.env.example` may hold that neither compose nor DOC reads: variables of the docker command itself (COMPOSE_BAKE: build with Buildx Bake)
OUTSIDE_NAMES = frozenset({"COMPOSE_BAKE"})
ENV_SETTING = re.compile(r"([A-Z][A-Z0-9_]*)=(.*)$")
ENV_ANOTHER_PAIR = re.compile(r"\s[A-Z][A-Z0-9_]*=")
ENV_COMMENT = re.compile(r"\s#")
# (names, services that must pass each one)
PASSED_ON: tuple[tuple[tuple[str, ...], tuple[str, ...]], ...] = (
    (("EMAIL_SEND_SUBJECT",), WORKERS),
    (("USER_AGENT_STR", "X_REQUESTED_WITH_VALUE", "DATA_API_CACHE_TTL_SECONDS", "ASSET_CACHING_ENABLED"), ("api",) + WORKERS),
    # the queue store's user name (crates/doc-jobs/src/config.rs reads it): the RUNBOOK named it and compose passed it to nobody
    (("DOC_REDIS_USERNAME",), ("api",) + WORKERS),
)


def as_dict(x: object) -> dict[str, object]:
    return {str(k): v for k, v in x.items()} if isinstance(x, dict) else {}


def runbook_rows(text: str) -> list[tuple[str, list[str], int]]:
    """(reaches, names, line number) of each row of the devops table: the table under HEADING, columns Variable | Reaches | ..."""
    lines = text.splitlines()
    try:
        start = lines.index(HEADING)
    except ValueError:
        return []
    rows: list[tuple[str, list[str], int]] = []
    seen_table = False
    for i in range(start + 1, len(lines)):
        line = lines[i]
        if line.startswith("|"):
            seen_table = True
            cells = [c.strip() for c in line.strip().strip("|").split("|")]
            if len(cells) < 2 or set(cells[0]) <= set("-: ") or cells[0].lower() == "variable":
                continue
            rows.append((cells[1].strip("` ").lower(), NAME.findall(cells[0]), i + 1))
        elif seen_table and line.strip():
            break  # first non-table text after the table
        elif line.startswith("#"):
            break
    return rows


def environments(compose: dict[str, object]) -> dict[str, dict[str, object]]:
    """service -> its environment as a dict (the list form `NAME` / `NAME=value` too; a bare NAME is None)."""
    out: dict[str, dict[str, object]] = {}
    for svc, body in as_dict(compose.get("services")).items():
        env = as_dict(body).get("environment")
        if isinstance(env, list):
            out[svc] = {(e.split("=", 1)[0]): (e.split("=", 1)[1] if "=" in e else None) for e in env if isinstance(e, str)}
        else:
            out[svc] = as_dict(env)
    return out


def code_lines(compose_text: str) -> str:
    """The compose file without its comment lines and trailing comments (a name in a comment is not a name that is passed)."""
    kept: list[str] = []
    for line in compose_text.splitlines():
        stripped = line.lstrip()
        if stripped.startswith("#"):
            continue
        kept.append(re.sub(r"\s+#.*$", "", line))
    return "\n".join(kept)


REDIS_SECRET_DIR = "/secrets"
REDIS_PASSWORD_IN_USE = "/secrets/redis_password_in_use"
REDIS_SECRET_INIT = "redis-secret-init"
REDIS_SECRET_VOLUME = "redis-secret"
SECRET_CONSUMERS = ("valkey", "api", "worker")


def depends_on_init(body: dict[str, object]) -> bool:
    """True when the service waits for the init step to complete successfully (the dict form of depends_on with that condition)."""
    deps = as_dict(body.get("depends_on"))
    return as_dict(deps.get(REDIS_SECRET_INIT)).get("condition") == "service_completed_successfully"


def mounts_secret_read_only(body: dict[str, object]) -> bool:
    volumes = body.get("volumes")
    return isinstance(volumes, list) and f"{REDIS_SECRET_VOLUME}:{REDIS_SECRET_DIR}:ro" in volumes


def check_queue_password(compose: dict[str, object], compose_text: str, core: dict[str, object], envs: dict[str, dict[str, object]]) -> list[str]:
    """The queue store's password: nobody has to set one. The init service makes it (or takes DOC_REDIS_PASSWORD / DOC_REDIS_PASSWORD_FILE), Valkey and the core services read it from the volume."""
    problems: list[str] = []
    code = code_lines(compose_text)
    if re.search(r"\$\{DOC_REDIS_PASSWORD(_FILE)?:?\?", code):
        problems.append("compose: DOC_REDIS_PASSWORD or DOC_REDIS_PASSWORD_FILE is a required variable (${NAME:?message}); nothing may need to be set, the init service makes the password")
    for found in re.finditer(r"\$\{DOC_REDIS_PASSWORD:?-([^}]*)\}", code):
        if found.group(1):
            problems.append(f"compose: DOC_REDIS_PASSWORD has a default password ({found.group(1)!r}) in a shipped file; the default must be empty")
    if "DOC_REDIS_PASSWORD" in core:
        problems.append("compose: x-core-env passes DOC_REDIS_PASSWORD; the services read the password from the volume (DOC_REDIS_PASSWORD_FILE), the host's value reaches only the init service")
    if core.get("DOC_REDIS_PASSWORD_FILE") != REDIS_PASSWORD_IN_USE:
        problems.append(f"compose: x-core-env DOC_REDIS_PASSWORD_FILE must be {REDIS_PASSWORD_IN_USE} (the file the init service writes), not {core.get('DOC_REDIS_PASSWORD_FILE')!r}")
    services = as_dict(compose.get("services"))
    init = as_dict(services.get(REDIS_SECRET_INIT))
    if not init:
        problems.append(f"compose: the {REDIS_SECRET_INIT} service (it makes the queue store's password the first time) is missing")
    else:
        image = init.get("image")
        if not (isinstance(image, str) and re.fullmatch(r"[^:@\s]+:[^:\s]*\d[^:\s]*", image)):
            problems.append(f"compose: {REDIS_SECRET_INIT} image {image!r} must be pinned to a version tag (as the other images are), not a floating one")
        if envs.get(REDIS_SECRET_INIT, {}).get("DOC_REDIS_PASSWORD") != "${DOC_REDIS_PASSWORD:-}":
            problems.append(f"compose: {REDIS_SECRET_INIT} must pass DOC_REDIS_PASSWORD: ${{DOC_REDIS_PASSWORD:-}} (the override is optional)")
        raw_volumes = init.get("volumes")
        init_volumes: list[object] = list(raw_volumes) if isinstance(raw_volumes, list) else []
        if f"{REDIS_SECRET_VOLUME}:{REDIS_SECRET_DIR}" not in init_volumes:
            problems.append(f"compose: {REDIS_SECRET_INIT} must mount the {REDIS_SECRET_VOLUME} volume at {REDIS_SECRET_DIR} (it is the only service that writes it)")
        if not any(isinstance(v, str) and v.startswith("${DOC_REDIS_PASSWORD_FILE:-/dev/null}:") for v in init_volumes):
            problems.append(f"compose: {REDIS_SECRET_INIT} must mount ${{DOC_REDIS_PASSWORD_FILE:-/dev/null}} (the optional password file of the host)")
        if init.get("restart") not in ("no", False, None):
            problems.append(f"compose: {REDIS_SECRET_INIT} runs once and must not be restarted (restart: \"no\")")
    for svc in SECRET_CONSUMERS:
        body = as_dict(services.get(svc))
        if not depends_on_init(body):
            problems.append(f"compose: {svc} must depend on {REDIS_SECRET_INIT} with condition service_completed_successfully")
        if not mounts_secret_read_only(body):
            problems.append(f"compose: {svc} must mount {REDIS_SECRET_VOLUME}:{REDIS_SECRET_DIR}:ro (read-only)")
    for svc, body_any in services.items():
        body = as_dict(body_any)
        if svc != REDIS_SECRET_INIT:
            volumes = body.get("volumes")
            if isinstance(volumes, list) and any(isinstance(v, str) and v.startswith(f"{REDIS_SECRET_VOLUME}:") and not v.endswith(":ro") for v in volumes):
                problems.append(f"compose: {svc} mounts the {REDIS_SECRET_VOLUME} volume read-write; only {REDIS_SECRET_INIT} writes it")
    if REDIS_SECRET_VOLUME not in as_dict(compose.get("volumes")):
        problems.append(f"compose: the volume {REDIS_SECRET_VOLUME} is not declared")
    valkey = as_dict(services.get("valkey"))
    command = valkey.get("command")
    words = [str(c) for c in command] if isinstance(command, list) else [str(command)] if command else []
    joined = " ".join(words)
    if "requirepass" in joined or "DOC_REDIS_PASSWORD" in joined or "$$" in joined:
        problems.append("compose: the valkey command line holds the password or reads it from the environment; the password reaches Valkey through the config include (a command line shows in `ps`)")
    valkey_env = envs.get("valkey", {})
    for name in ("DOC_REDIS_PASSWORD", "REDISCLI_AUTH"):
        if name in valkey_env:
            problems.append(f"compose: the valkey service has {name} in its environment; the password is read from the file in the volume")
    health = as_dict(valkey.get("healthcheck")).get("test")
    if REDIS_PASSWORD_IN_USE not in " ".join(str(c) for c in health) if isinstance(health, list) else True:
        problems.append(f"compose: the valkey health check must read the password from {REDIS_PASSWORD_IN_USE} (REDISCLI_AUTH)")
    if valkey.get("ports"):
        problems.append("compose: the valkey service publishes a port; the queue store stays private to the compose network")
    return problems


def check_valkey_conf(conf_text: str) -> list[str]:
    """containers/valkey.conf: protected mode on, the bind kept, the password from the include file only, no password in the file."""
    problems: list[str] = []
    if re.search(r"^\s*protected-mode\s+no\b", conf_text, re.M) or not re.search(r"^\s*protected-mode\s+yes\b", conf_text, re.M):
        problems.append("containers/valkey.conf: protected-mode is not `yes`")
    if not re.search(r"^\s*bind\s+0\.0\.0\.0\s*$", conf_text, re.M):
        problems.append("containers/valkey.conf: the bind (`bind 0.0.0.0`: the compose network; the port is not published) has changed")
    if re.search(r"^\s*requirepass\s+\S", conf_text, re.M):
        problems.append("containers/valkey.conf: a password is written in the file")
    if not re.search(rf"^\s*include\s+{re.escape(REDIS_SECRET_DIR)}/valkey-auth\.conf\s*$", conf_text, re.M):
        problems.append(f"containers/valkey.conf: it must include {REDIS_SECRET_DIR}/valkey-auth.conf (the `requirepass` the init service writes)")
    return problems


def check(runbook_text: str, compose_text: str) -> list[str]:
    problems: list[str] = []
    compose = as_dict(yaml.safe_load(compose_text))
    envs = environments(compose)
    keys = {k for env in envs.values() for k in env}
    in_values = {n for env in envs.values() for v in env.values() if isinstance(v, str) for n in INTERPOLATED.findall(v)}
    anywhere = set(INTERPOLATED.findall(code_lines(compose_text)))

    rows = runbook_rows(runbook_text)
    if not rows:
        problems.append(f"RUNBOOK: no table under {HEADING!r}")
    for reaches, names, line in rows:
        if not names:
            problems.append(f"RUNBOOK line {line}: a row of the devops table names no variable (names go in backticks in the first column)")
        for name in names:
            if reaches == "container":
                if name not in keys and name not in in_values:
                    problems.append(f"RUNBOOK line {line}: {name} is in the devops table as a container variable but no `environment:` block of docker-compose.yml passes it")
            elif reaches == "image":
                if name in keys:
                    problems.append(f"RUNBOOK line {line}: {name} is baked into the image (row marked `image`) but an `environment:` block of docker-compose.yml passes it, which replaces or deletes the baked value")
            elif reaches == "compose":
                if name not in anywhere:
                    problems.append(f"RUNBOOK line {line}: {name} is in the devops table as a compose setting but docker-compose.yml never interpolates ${{{name}}}")
            else:
                problems.append(f"RUNBOOK line {line}: the second column of the devops table must be `container`, `compose` or `image`, not {reaches!r}")

    services = as_dict(compose.get("services"))
    for svc, body in services.items():
        image = as_dict(body).get("image")
        if isinstance(image, str) and image.startswith("wycliffeassociates/doc-rs-") and not re.search(r"\$\{DOC_RS_TAG:-\$\{IMAGE_TAG:-[^}]+\}\}$", image):
            problems.append(f"compose: {svc} image {image!r} must end in ${{DOC_RS_TAG:-${{IMAGE_TAG:-...}}}} (DOC_RS_TAG, else the old name IMAGE_TAG)")
    core = as_dict(compose.get("x-core-env"))
    redis = core.get("DOC_JOBD_REDIS_URL")
    if not (isinstance(redis, str) and re.match(r"\$\{DOC_JOBD_REDIS_URL:-[^}$]+\}$", redis)):
        problems.append(f"compose: x-core-env DOC_JOBD_REDIS_URL must be ${{DOC_JOBD_REDIS_URL:-<valkey>}} (no CELERY_BROKER_URL), not {redis!r}")
    approval = core.get("DOC_L10N_APPROVAL")
    if not (isinstance(approval, str) and re.fullmatch(r"\$\{DOC_L10N_APPROVAL:-required\}", approval)):
        problems.append(f"compose: x-core-env DOC_L10N_APPROVAL must be ${{DOC_L10N_APPROVAL:-required}} (the demo opts in to draft in docker-compose.demo.yml), not {approval!r}")
    api_env = envs.get("api", {})
    for name, default in REVIEW_DEFAULTS:
        value = api_env.get(name)
        if not (isinstance(value, str) and value == "${" + name + ":-" + default + "}"):
            problems.append(f"compose: the api must pass {name}: ${{{name}:-{default}}} (review mode is on by default and refused on the production host; DOC_REVIEW_MODE=off turns it off), not {value!r}")
    if REMOVED_REVIEW_NAME in api_env or any(REMOVED_REVIEW_NAME in str(v) for v in api_env.values()):
        problems.append(f"compose: the api passes {REMOVED_REVIEW_NAME}; the allow list is replaced by DOC_REVIEW_DENY_HOSTS")
    if any(REMOVED_REVIEW_NAME in names for _, names, _ in rows):
        problems.append(f"RUNBOOK: {REMOVED_REVIEW_NAME} still has a row in the devops table; the allow list is replaced by DOC_REVIEW_DENY_HOSTS")
    listed = {n for _, names, _ in rows for n in names}
    for name in REVIEW_NAMES:
        if name not in listed:
            problems.append(f"RUNBOOK: {name} has no row in the devops table")
    problems += check_queue_password(compose, compose_text, core, envs)
    conf = Path(__file__).resolve().parent.parent / "containers" / "valkey.conf"
    if conf.is_file():
        problems += check_valkey_conf(conf.read_text(encoding="utf-8"))
    for svc in FRONTENDS:
        env = envs.get(svc)
        if env is None:
            problems.append(f"compose: service {svc} not found")
            continue
        for name in VERSION_NAMES:
            if name in env:
                problems.append(f"compose: {svc} lists {name} ({env[name]!r}); a default replaces the version baked into the image and a bare name deletes it: leave the name out")
    for svc in ("api",) + WORKERS:
        user = envs.get(svc, {}).get("DOC_REDIS_USERNAME")
        if user is not None and user != "${DOC_REDIS_USERNAME:-}":
            problems.append(f"compose: {svc} DOC_REDIS_USERNAME must be ${{DOC_REDIS_USERNAME:-}} (blank by default: the bundled Valkey has only the default user), not {user!r}")
    for wanted, svcs in PASSED_ON:
        for svc in svcs:
            for name in wanted:
                if name not in envs.get(svc, {}):
                    problems.append(f"compose: {svc} does not pass {name} on (a value set on the host would never reach the container)")
    return problems


def known_names(runbook_text: str, compose_text: str) -> set[str]:
    """Every name the RUNBOOK's devops table, an `environment:` block, an interpolation of docker-compose.yml or OUTSIDE_NAMES holds."""
    compose = as_dict(yaml.safe_load(compose_text))
    envs = environments(compose)
    names = {k for env in envs.values() for k in env}
    names |= {n for env in envs.values() for v in env.values() if isinstance(v, str) for n in INTERPOLATED.findall(v)}
    names |= set(INTERPOLATED.findall(code_lines(compose_text)))
    names |= {n for _, row_names, _ in runbook_rows(runbook_text) for n in row_names}
    return names | OUTSIDE_NAMES


def env_value_problem(value: str) -> str | None:
    """What is wrong with the text after `NAME=` of a .env line, as Compose reads it: a value, then optionally whitespace, `#` and a comment."""
    if value[:1] in ("'", '"'):
        close = value.find(value[0], 1)
        if close < 0:
            return "a quote that is not closed"
        rest = value[close + 1 :]
        if rest.strip() and not (rest[0].isspace() and rest.lstrip().startswith("#")):
            return "text after the closing quote that is not a whitespace-then-# comment"
        return None
    comment = ENV_COMMENT.search(value)
    body = value[: comment.start()] if comment else value
    if ENV_ANOTHER_PAIR.search(body):
        return "more than one NAME= pair (Compose reads one setting per line: the first value would run to the end of the line)"
    if len(body.split()) > 1:
        return "trailing text after the value that is not a whitespace-then-# comment"
    return None


def check_env_example(env_text: str, known: set[str]) -> list[str]:
    """The problems of a .env.example: a line with several pairs, trailing text after a value, a name twice, a name nobody reads."""
    problems: list[str] = []
    first_line: dict[str, int] = {}
    for number, raw in enumerate(env_text.splitlines(), 1):
        line = raw.strip()
        if line.startswith("#"):
            line = line[1:].lstrip()  # a commented-out setting: `# NAME=value`
        found = ENV_SETTING.match(line)
        if not found:
            continue  # a comment or a blank line
        name, value = found.group(1), found.group(2)
        problem = env_value_problem(value)
        if problem:
            problems.append(f".env.example line {number}: {name}: {problem}")
        if name in first_line:
            problems.append(f".env.example line {number}: {name} appears twice (first on line {first_line[name]})")
        else:
            first_line[name] = number
        if name not in known:
            problems.append(f".env.example line {number}: {name} is not a name the RUNBOOK's devops table or docker-compose.yml knows (an outside name goes in OUTSIDE_NAMES)")
    return problems


DEMO_SERVICES = ("api", "worker", "worker-apps")


def check_demo(demo_text: str) -> list[str]:
    """The demo overlay opts in to `draft` for every service that reads DOC_L10N_APPROVAL, and sets nothing else of the approval."""
    demo = as_dict(yaml.safe_load(demo_text))
    services = as_dict(demo.get("services"))
    problems: list[str] = []
    for svc in DEMO_SERVICES:
        env = as_dict(as_dict(services.get(svc)).get("environment"))
        value = env.get("DOC_L10N_APPROVAL")
        if not (isinstance(value, str) and re.fullmatch(r"\$\{DOC_L10N_APPROVAL:-draft\}", value)):
            problems.append(f"demo overlay: {svc} must set DOC_L10N_APPROVAL: ${{DOC_L10N_APPROVAL:-draft}}, not {value!r}")
    return problems


def check_review_overlay_removed(exists: bool) -> list[str]:
    """The review overlay existed to turn the mode on for a development machine; with the mode on by default it is redundant and is gone."""
    return ["docker-compose.review.yml exists: review mode is on by default, so the overlay is redundant and was removed"] if exists else []


def check_env_example_review(text: str) -> list[str]:
    """.env.example shows each review setting once, commented out, on a line of its own (the defaults need no line set), and no longer shows the old allow list."""
    problems: list[str] = []
    for name in REVIEW_NAMES:
        lines = [ln for ln in text.splitlines() if re.match(rf"#?\s*{name}=", ln)]
        if len(lines) != 1:
            problems.append(f".env.example: {name} must be shown on exactly one line, found {len(lines)}")
        elif not lines[0].startswith("# "):
            problems.append(f".env.example: {name} must be commented out (review mode is on by default and refused on the production host)")
    if any(re.match(rf"#?\s*{REMOVED_REVIEW_NAME}=", ln) for ln in text.splitlines()):
        problems.append(f".env.example: {REMOVED_REVIEW_NAME} (the old allow list) must not be shown; DOC_REVIEW_DENY_HOSTS replaces it")
    return problems


SELF_DEMO = """
services:
  api: {environment: {DOC_L10N_APPROVAL: "${DOC_L10N_APPROVAL:-draft}"}}
  worker: {environment: {DOC_L10N_APPROVAL: "${DOC_L10N_APPROVAL:-draft}"}}
  worker-apps: {environment: {DOC_L10N_APPROVAL: "${DOC_L10N_APPROVAL:-draft}"}}
"""

SELF_RUNBOOK = f"""## 2. Configuration

{HEADING}

| Variable | Reaches | Required | Default | Purpose |
|---|---|---|---|---|
| `DATA_API_URL` | container | yes | none | data API |
| `DOC_SOURCE_FIX_HINT` | container | no | `neutral` | hint |
| `DOC_REVIEW_MODE` | container | no | `on` | review mode |
| `DOC_REVIEW_DENY_HOSTS` | container | no | `doc.bibleineverylanguage.org` | review deny list |
| `DOC_RS_TAG` (alias `IMAGE_TAG`) | compose | no | `local` | tag |
| `PUBLIC_DOC_VERSION` | image | no | the sha | footer |
| `API_MEM`, `API_CPUS` | compose | no | 768m | sizing |

Text after the table.
"""

SELF_COMPOSE = """
x-core-env: &core-env
  DATA_API_URL: ${DATA_API_URL:-x}
  DOC_JOBD_REDIS_URL: ${DOC_JOBD_REDIS_URL:-redis://valkey:6379/0}
  USER_AGENT_STR: ${USER_AGENT_STR:-}
  X_REQUESTED_WITH_VALUE: ${X_REQUESTED_WITH_VALUE:-}
  DATA_API_CACHE_TTL_SECONDS: ${DATA_API_CACHE_TTL_SECONDS:-}
  ASSET_CACHING_ENABLED: ${ASSET_CACHING_ENABLED:-}
  DOC_L10N_APPROVAL: ${DOC_L10N_APPROVAL:-required}
  DOC_REDIS_PASSWORD_FILE: /secrets/redis_password_in_use
  DOC_REDIS_USERNAME: ${DOC_REDIS_USERNAME:-}
services:
  redis-secret-init:
    image: valkey/valkey:9.2.0-alpine
    environment:
      DOC_REDIS_PASSWORD: ${DOC_REDIS_PASSWORD:-}
    volumes:
      - redis-secret:/secrets
      - ./containers/redis-secret-init.sh:/init/redis-secret-init.sh:ro
      - ${DOC_REDIS_PASSWORD_FILE:-/dev/null}:/override/redis_password:ro
    restart: "no"
  valkey:
    image: valkey/valkey:9
    command: ["valkey-server", "/conf"]
    volumes:
      - redis-secret:/secrets:ro
    depends_on:
      redis-secret-init:
        condition: service_completed_successfully
    healthcheck:
      test: ["CMD-SHELL", "REDISCLI_AUTH=\\"$$(cat /secrets/redis_password_in_use)\\" valkey-cli ping | grep -q PONG"]
  api:
    image: wycliffeassociates/doc-rs-core:${DOC_RS_TAG:-${IMAGE_TAG:-local}}
    environment: {<<: *core-env, DOC_REVIEW_MODE: "${DOC_REVIEW_MODE:-on}", DOC_REVIEW_DENY_HOSTS: "${DOC_REVIEW_DENY_HOSTS:-doc.bibleineverylanguage.org}"}
    mem_limit: ${API_MEM:-768m}
    cpus: ${API_CPUS:-1.0}
    volumes:
      - redis-secret:/secrets:ro
    depends_on:
      redis-secret-init:
        condition: service_completed_successfully
  worker:
    image: wycliffeassociates/doc-rs-worker:${DOC_RS_TAG:-${IMAGE_TAG:-local}}
    volumes:
      - redis-secret:/secrets:ro
    depends_on:
      redis-secret-init:
        condition: service_completed_successfully
    environment: {<<: *core-env, EMAIL_SEND_SUBJECT: "${EMAIL_SEND_SUBJECT:-}"}
  worker-apps:
    image: wycliffeassociates/doc-rs-worker:${DOC_RS_TAG:-${IMAGE_TAG:-local}}
    environment: {<<: *core-env, EMAIL_SEND_SUBJECT: "${EMAIL_SEND_SUBJECT:-}"}
  frontend:
    image: wycliffeassociates/doc-rs-frontend:${DOC_RS_TAG:-${IMAGE_TAG:-local}}
    environment:
      PUBLIC_SOURCE_FIX_HINT: ${DOC_SOURCE_FIX_HINT:-neutral}
  frontend-passages:
    image: wycliffeassociates/doc-rs-frontend-passages:${DOC_RS_TAG:-${IMAGE_TAG:-local}}
    environment: [PUBLIC_BACKEND_API_URL]
  frontend-stet:
    image: wycliffeassociates/doc-rs-frontend-stet:${DOC_RS_TAG:-${IMAGE_TAG:-local}}
    environment:
      PUBLIC_BACKEND_API_URL: ${PUBLIC_BACKEND_API_URL:-x}
volumes:
  redis-secret:
"""

SELF_CONF = """# valkey
include /secrets/valkey-auth.conf
bind 0.0.0.0
protected-mode yes
port 6379
"""


# the shape of the old .env.example (several pairs on a line) and of the fixed one (one setting per line)
SELF_ENV_NAMES = {"DOC_REDIS_PASSWORD", "API_HOST_PORT", "FILESERVER_HOST_PORT", "FRONTEND_HOST_PORT", "USER_AGENT_STR", "X_REQUESTED_WITH_VALUE", "BACKEND_CORS_ORIGINS", "COMPOSE_BAKE"}
SELF_ENV_OLD = """# Copy to .env to override.
# DOC_REDIS_PASSWORD=                      # optional: the password of the queue store (generated when blank)
# BACKEND_CORS_ORIGINS=["http://localhost:8001","http://127.0.0.1:8001"]
# API_HOST_PORT=5005  FILESERVER_HOST_PORT=8089  FRONTEND_HOST_PORT=8001
# USER_AGENT_STR=  X_REQUESTED_WITH_VALUE=   # blank = wa-doc, WA-Tool-Doc
#   The old product's three names are enough: SEND_EMAIL=true, FROM_EMAIL_ADDRESS and SMTP_PASSWORD.
"""
SELF_ENV_NEW = """# Copy to .env to override.
# DOC_REDIS_PASSWORD=                      # optional: the password of the queue store (generated when blank)
# BACKEND_CORS_ORIGINS=["http://localhost:8001","http://127.0.0.1:8001"]
# API_HOST_PORT=5005
# FILESERVER_HOST_PORT=8089                # the documents' port
# FRONTEND_HOST_PORT=8001
# USER_AGENT_STR=                          # blank = wa-doc
# X_REQUESTED_WITH_VALUE=                  # blank = WA-Tool-Doc
#   The old product's three names are enough: SEND_EMAIL=true, FROM_EMAIL_ADDRESS and SMTP_PASSWORD.
# COMPOSE_BAKE=true                        # read by the docker command itself, not by DOC
"""


def self_test() -> int:
    failures: list[str] = []
    cases = 0

    def expect(label: str, runbook: str, compose: str, fragment: str | None) -> None:
        nonlocal cases
        cases += 1
        found = check(runbook, compose)
        if fragment is None and found:
            failures.append(f"{label}: expected a pass, got {found}")
        if fragment is not None and not any(fragment in p for p in found):
            failures.append(f"{label}: expected a problem containing {fragment!r}, got {found}")

    expect("good", SELF_RUNBOOK, SELF_COMPOSE, None)
    expect("missing container name", SELF_RUNBOOK + "", SELF_COMPOSE.replace("  DATA_API_URL: ${DATA_API_URL:-x}\n", ""), "DATA_API_URL is in the devops table")
    expect("compose-only name never interpolated", SELF_RUNBOOK, SELF_COMPOSE.replace("${API_CPUS:-1.0}", "1.0"), "API_CPUS is in the devops table as a compose setting")
    expect("a name only in a comment does not count", SELF_RUNBOOK, SELF_COMPOSE.replace("${API_CPUS:-1.0}", "1.0") + "# ${API_CPUS}\n", "API_CPUS")
    expect("unmarked row", SELF_RUNBOOK.replace("| container | yes | none", "| somewhere | yes | none"), SELF_COMPOSE, "must be `container`, `compose` or `image`")
    expect("no table", "## nothing\n", SELF_COMPOSE, "no table under")
    expect("tag without the old name", SELF_RUNBOOK, SELF_COMPOSE.replace("wycliffeassociates/doc-rs-core:${DOC_RS_TAG:-${IMAGE_TAG:-local}}", "wycliffeassociates/doc-rs-core:${DOC_RS_TAG:-local}"), "must end in")
    expect("queue address without its own name", SELF_RUNBOOK, SELF_COMPOSE.replace("${DOC_JOBD_REDIS_URL:-redis://valkey:6379/0}", "redis://valkey:6379/0"), "DOC_JOBD_REDIS_URL must be")
    expect("queue address falls back to the Celery name", SELF_RUNBOOK, SELF_COMPOSE.replace("${DOC_JOBD_REDIS_URL:-redis://valkey:6379/0}", "${DOC_JOBD_REDIS_URL:-${CELERY_BROKER_URL:-redis://valkey:6379/0}}"), "DOC_JOBD_REDIS_URL must be")
    expect("a default replaces the baked version", SELF_RUNBOOK, SELF_COMPOSE.replace("  frontend-stet:\n    image: wycliffeassociates/doc-rs-frontend-stet:${DOC_RS_TAG:-${IMAGE_TAG:-local}}\n    environment:\n", "  frontend-stet:\n    image: wycliffeassociates/doc-rs-frontend-stet:${DOC_RS_TAG:-${IMAGE_TAG:-local}}\n    environment:\n      PUBLIC_DOC_VERSION: ${PUBLIC_DOC_VERSION:-rs-build}\n"), "frontend-stet lists PUBLIC_DOC_VERSION")
    expect("a bare name deletes the baked version", SELF_RUNBOOK, SELF_COMPOSE.replace("environment: [PUBLIC_BACKEND_API_URL]", "environment: [PUBLIC_BACKEND_API_URL, PUBLIC_DOC_BUILD_TIMESTAMP]"), "frontend-passages lists PUBLIC_DOC_BUILD_TIMESTAMP")
    expect("an image row that compose passes", SELF_RUNBOOK, SELF_COMPOSE.replace("environment: [PUBLIC_BACKEND_API_URL]", "environment: [PUBLIC_BACKEND_API_URL, PUBLIC_DOC_VERSION]"), "baked into the image")
    expect("a worker without the subject", SELF_RUNBOOK, SELF_COMPOSE.replace('environment: {<<: *core-env, EMAIL_SEND_SUBJECT: "${EMAIL_SEND_SUBJECT:-}"}\n  worker-apps', "environment: {<<: *core-env}\n  worker-apps"), "worker does not pass EMAIL_SEND_SUBJECT")
    expect("the queue store's user name is not passed on", SELF_RUNBOOK, SELF_COMPOSE.replace("  DOC_REDIS_USERNAME: ${DOC_REDIS_USERNAME:-}\n", ""), "api does not pass DOC_REDIS_USERNAME on")
    expect("the queue store's user name has a default", SELF_RUNBOOK, SELF_COMPOSE.replace("${DOC_REDIS_USERNAME:-}", "${DOC_REDIS_USERNAME:-doc}"), "DOC_REDIS_USERNAME must be ${DOC_REDIS_USERNAME:-}")
    expect("the user name in the devops table, and passed on", SELF_RUNBOOK.replace("| `DOC_RS_TAG`", "| `DOC_REDIS_USERNAME` | container | no | none | user name |\n| `DOC_RS_TAG`"), SELF_COMPOSE, None)
    expect("the user name in the devops table, not passed on", SELF_RUNBOOK.replace("| `DOC_RS_TAG`", "| `DOC_REDIS_USERNAME` | container | no | none | user name |\n| `DOC_RS_TAG`"), SELF_COMPOSE.replace("  DOC_REDIS_USERNAME: ${DOC_REDIS_USERNAME:-}\n", ""), "DOC_REDIS_USERNAME")
    expect("the approval defaults to draft", SELF_RUNBOOK, SELF_COMPOSE.replace("${DOC_L10N_APPROVAL:-required}", "${DOC_L10N_APPROVAL:-draft}"), "DOC_L10N_APPROVAL must be")
    # the queue store's password (changed from "compose refuses to start without DOC_REDIS_PASSWORD" to "nothing needs setting; the init service makes it"):
    # the three cases that asserted the old shape (a default password, the password not passed, valkey without --requirepass) now assert the new one
    expect("the queue password has a default", SELF_RUNBOOK, SELF_COMPOSE.replace("DOC_REDIS_PASSWORD: ${DOC_REDIS_PASSWORD:-}", "DOC_REDIS_PASSWORD: ${DOC_REDIS_PASSWORD:-changeme}"), "has a default password")
    expect("the queue password is a required variable again", SELF_RUNBOOK, SELF_COMPOSE.replace("DOC_REDIS_PASSWORD: ${DOC_REDIS_PASSWORD:-}", "DOC_REDIS_PASSWORD: ${DOC_REDIS_PASSWORD:?set it}"), "is a required variable")
    expect("the password file is a required variable", SELF_RUNBOOK, SELF_COMPOSE.replace("${DOC_REDIS_PASSWORD_FILE:-/dev/null}", "${DOC_REDIS_PASSWORD_FILE:?set it}"), "is a required variable")
    expect("the services are not given a password file", SELF_RUNBOOK, SELF_COMPOSE.replace("  DOC_REDIS_PASSWORD_FILE: /secrets/redis_password_in_use\n", ""), "x-core-env DOC_REDIS_PASSWORD_FILE must be")
    expect("the services read another file", SELF_RUNBOOK, SELF_COMPOSE.replace("DOC_REDIS_PASSWORD_FILE: /secrets/redis_password_in_use", "DOC_REDIS_PASSWORD_FILE: /secrets/redis_password"), "x-core-env DOC_REDIS_PASSWORD_FILE must be")
    expect("the host's password goes to the services in the environment", SELF_RUNBOOK, SELF_COMPOSE.replace("  DOC_REDIS_PASSWORD_FILE: /secrets/redis_password_in_use\n", "  DOC_REDIS_PASSWORD_FILE: /secrets/redis_password_in_use\n  DOC_REDIS_PASSWORD: ${DOC_REDIS_PASSWORD:-}\n"), "x-core-env passes DOC_REDIS_PASSWORD")
    expect("no init service", SELF_RUNBOOK, SELF_COMPOSE.replace("  redis-secret-init:\n    image", "  redis-secret-other:\n    image"), "redis-secret-init service (it makes the queue store's password the first time) is missing")
    expect("an unpinned init image", SELF_RUNBOOK, SELF_COMPOSE.replace("image: valkey/valkey:9.2.0-alpine", "image: valkey/valkey:latest"), "must be pinned to a version tag")
    expect("an init image with no tag", SELF_RUNBOOK, SELF_COMPOSE.replace("image: valkey/valkey:9.2.0-alpine", "image: valkey/valkey"), "must be pinned to a version tag")
    expect("the init service does not take the override", SELF_RUNBOOK, SELF_COMPOSE.replace("      DOC_REDIS_PASSWORD: ${DOC_REDIS_PASSWORD:-}\n    volumes:\n      - redis-secret:/secrets\n", "    volumes:\n      - redis-secret:/secrets\n"), "must pass DOC_REDIS_PASSWORD")
    expect("the init service does not mount the host's password file", SELF_RUNBOOK, SELF_COMPOSE.replace("      - ${DOC_REDIS_PASSWORD_FILE:-/dev/null}:/override/redis_password:ro\n", ""), "must mount ${DOC_REDIS_PASSWORD_FILE:-/dev/null}")
    expect("the init service does not write the volume", SELF_RUNBOOK, SELF_COMPOSE.replace("      - redis-secret:/secrets\n      - ./containers", "      - ./containers"), "must mount the redis-secret volume at /secrets")
    expect("the init service is restarted", SELF_RUNBOOK, SELF_COMPOSE.replace('    restart: "no"\n', "    restart: always\n"), "must not be restarted")
    expect("valkey does not wait for the init service", SELF_RUNBOOK, SELF_COMPOSE.replace("    depends_on:\n      redis-secret-init:\n        condition: service_completed_successfully\n    healthcheck:", "    healthcheck:"), "valkey must depend on redis-secret-init")
    expect("the api waits for the start of the init service only", SELF_RUNBOOK, SELF_COMPOSE.replace("    cpus: ${API_CPUS:-1.0}\n    volumes:\n      - redis-secret:/secrets:ro\n    depends_on:\n      redis-secret-init:\n        condition: service_completed_successfully\n", "    cpus: ${API_CPUS:-1.0}\n    volumes:\n      - redis-secret:/secrets:ro\n    depends_on:\n      redis-secret-init:\n        condition: service_started\n"), "api must depend on redis-secret-init")
    expect("the worker does not mount the volume", SELF_RUNBOOK, SELF_COMPOSE.replace("    volumes:\n      - redis-secret:/secrets:ro\n    depends_on:\n      redis-secret-init:\n        condition: service_completed_successfully\n    environment: {<<: *core-env, EMAIL_SEND_SUBJECT", "    depends_on:\n      redis-secret-init:\n        condition: service_completed_successfully\n    environment: {<<: *core-env, EMAIL_SEND_SUBJECT"), "worker must mount redis-secret:/secrets:ro")
    expect("a service mounts the volume read-write", SELF_RUNBOOK, SELF_COMPOSE.replace("  worker:\n    image: wycliffeassociates/doc-rs-worker:${DOC_RS_TAG:-${IMAGE_TAG:-local}}\n    volumes:\n      - redis-secret:/secrets:ro", "  worker:\n    image: wycliffeassociates/doc-rs-worker:${DOC_RS_TAG:-${IMAGE_TAG:-local}}\n    volumes:\n      - redis-secret:/secrets"), "mounts the redis-secret volume read-write")
    expect("the volume is not declared", SELF_RUNBOOK, SELF_COMPOSE.replace("volumes:\n  redis-secret:\n", ""), "the volume redis-secret is not declared")
    expect("valkey is started with the password on its command line", SELF_RUNBOOK, SELF_COMPOSE.replace('["valkey-server", "/conf"]', '["valkey-server", "/conf", "--requirepass", "x"]'), "valkey command line holds the password")
    expect("valkey reads the password from its environment", SELF_RUNBOOK, SELF_COMPOSE.replace('["valkey-server", "/conf"]', '["sh", "-c", "exec valkey-server /conf --requirepass $$DOC_REDIS_PASSWORD"]'), "valkey command line holds the password")
    expect("valkey gets the password in its environment", SELF_RUNBOOK, SELF_COMPOSE.replace("  valkey:\n    image: valkey/valkey:9\n", "  valkey:\n    image: valkey/valkey:9\n    environment: {REDISCLI_AUTH: x}\n"), "valkey service has REDISCLI_AUTH in its environment")
    expect("the health check does not read the file", SELF_RUNBOOK, SELF_COMPOSE.replace("REDISCLI_AUTH=", "REDIS=").replace("/secrets/redis_password_in_use)", "/secrets/other)"), "health check must read the password from")
    expect("valkey publishes its port", SELF_RUNBOOK, SELF_COMPOSE.replace('    command: ["valkey-server", "/conf"]\n', '    command: ["valkey-server", "/conf"]\n    ports: ["6379:6379"]\n'), "publishes a port")
    expect("the approval has no default", SELF_RUNBOOK, SELF_COMPOSE.replace("  DOC_L10N_APPROVAL: ${DOC_L10N_APPROVAL:-required}\n", ""), "DOC_L10N_APPROVAL must be")
    # the review defaults: changed from "off, no host" to "on, production refused"
    expect("review mode defaults to off", SELF_RUNBOOK, SELF_COMPOSE.replace("${DOC_REVIEW_MODE:-on}", "${DOC_REVIEW_MODE:-off}"), "the api must pass DOC_REVIEW_MODE")
    expect("review mode is not passed", SELF_RUNBOOK, SELF_COMPOSE.replace('DOC_REVIEW_MODE: "${DOC_REVIEW_MODE:-on}", ', ""), "the api must pass DOC_REVIEW_MODE")
    expect("the deny list is blank by default", SELF_RUNBOOK, SELF_COMPOSE.replace("${DOC_REVIEW_DENY_HOSTS:-doc.bibleineverylanguage.org}", "${DOC_REVIEW_DENY_HOSTS:-}"), "the api must pass DOC_REVIEW_DENY_HOSTS")
    expect("the deny list names another host by default", SELF_RUNBOOK, SELF_COMPOSE.replace("${DOC_REVIEW_DENY_HOSTS:-doc.bibleineverylanguage.org}", "${DOC_REVIEW_DENY_HOSTS:-doc-dev.walink.org}"), "the api must pass DOC_REVIEW_DENY_HOSTS")
    expect("the deny list is not passed", SELF_RUNBOOK, SELF_COMPOSE.replace(', DOC_REVIEW_DENY_HOSTS: "${DOC_REVIEW_DENY_HOSTS:-doc.bibleineverylanguage.org}"', ""), "the api must pass DOC_REVIEW_DENY_HOSTS")
    expect("the old allow list is still passed", SELF_RUNBOOK, SELF_COMPOSE.replace('}"}\n    mem_limit', '}", DOC_REVIEW_HOSTS: "${DOC_REVIEW_HOSTS:-}"}\n    mem_limit'), "the allow list is replaced by DOC_REVIEW_DENY_HOSTS")
    expect("the old allow list still has a RUNBOOK row", SELF_RUNBOOK.replace("| `DOC_RS_TAG`", "| `DOC_REVIEW_HOSTS` | container | no | blank | old |\n| `DOC_RS_TAG`"), SELF_COMPOSE, "DOC_REVIEW_HOSTS still has a row")
    expect("review mode passed to a worker only", SELF_RUNBOOK, SELF_COMPOSE.replace('DOC_REVIEW_MODE: "${DOC_REVIEW_MODE:-on}", ', "").replace('environment: {<<: *core-env, EMAIL_SEND_SUBJECT: "${EMAIL_SEND_SUBJECT:-}"}\n  worker-apps', 'environment: {<<: *core-env, DOC_REVIEW_MODE: "${DOC_REVIEW_MODE:-on}", EMAIL_SEND_SUBJECT: "${EMAIL_SEND_SUBJECT:-}"}\n  worker-apps'), "the api must pass DOC_REVIEW_MODE")
    expect("review mode without a RUNBOOK row", SELF_RUNBOOK.replace("| `DOC_REVIEW_MODE` | container | no | `on` | review mode |\n", ""), SELF_COMPOSE, "DOC_REVIEW_MODE has no row")
    expect("the deny list without a RUNBOOK row", SELF_RUNBOOK.replace("| `DOC_REVIEW_DENY_HOSTS` | container | no | `doc.bibleineverylanguage.org` | review deny list |\n", ""), SELF_COMPOSE, "DOC_REVIEW_DENY_HOSTS has no row")
    conf_cases = (
        ("conf good", SELF_CONF, None),
        ("conf protected mode off", SELF_CONF.replace("protected-mode yes", "protected-mode no"), "protected-mode is not `yes`"),
        ("conf protected mode removed", SELF_CONF.replace("protected-mode yes\n", ""), "protected-mode is not `yes`"),
        ("conf bind changed", SELF_CONF.replace("bind 0.0.0.0", "bind 0.0.0.0 ::"), "the bind"),
        ("conf password written in the file", SELF_CONF + "requirepass hunter2\n", "a password is written in the file"),
        ("conf without the include", SELF_CONF.replace("include /secrets/valkey-auth.conf\n", ""), "it must include /secrets/valkey-auth.conf"),
    )
    for label, conf_text, fragment in conf_cases:
        cases += 1
        found = check_valkey_conf(conf_text)
        if fragment is None and found:
            failures.append(f"{label}: expected a pass, got {found}")
        if fragment is not None and not any(fragment in p for p in found):
            failures.append(f"{label}: expected a problem containing {fragment!r}, got {found}")
    review_cases = 0

    for label, exists, fragment in (("gone", False, None), ("still there", True, "is redundant and was removed")):
        review_cases += 1
        found = check_review_overlay_removed(exists)
        if fragment is None and found:
            failures.append(f"review overlay {label}: expected a pass, got {found}")
        if fragment is not None and not any(fragment in p for p in found):
            failures.append(f"review overlay {label}: expected a problem containing {fragment!r}, got {found}")
    env_review_good = "# DOC_REVIEW_MODE=on                     # review mode\n# DOC_REVIEW_DENY_HOSTS=doc.bibleineverylanguage.org  # deny list\n"
    for label, text, fragment in (
        ("good", env_review_good, None),
        ("the mode is missing", "# DOC_REVIEW_DENY_HOSTS=x\n", "DOC_REVIEW_MODE must be shown on exactly one line, found 0"),
        ("the deny list twice", env_review_good + "# DOC_REVIEW_DENY_HOSTS=x\n", "DOC_REVIEW_DENY_HOSTS must be shown on exactly one line, found 2"),
        ("the mode set", env_review_good.replace("# DOC_REVIEW_MODE=on", "DOC_REVIEW_MODE=off"), "DOC_REVIEW_MODE must be commented out"),
        ("the old allow list is shown", env_review_good + "# DOC_REVIEW_HOSTS=localhost\n", "must not be shown"),
    ):
        review_cases += 1
        found = check_env_example_review(text)
        if fragment is None and found:
            failures.append(f".env.example review {label}: expected a pass, got {found}")
        if fragment is not None and not any(fragment in p for p in found):
            failures.append(f".env.example review {label}: expected a problem containing {fragment!r}, got {found}")
    env_cases = 0

    def expect_env(label: str, text: str, fragment: str | None, known: set[str] = SELF_ENV_NAMES) -> None:
        nonlocal env_cases
        env_cases += 1
        found = check_env_example(text, known)
        if fragment is None and found:
            failures.append(f".env.example {label}: expected a pass, got {found}")
        if fragment is not None and not any(fragment in p for p in found):
            failures.append(f".env.example {label}: expected a problem containing {fragment!r}, got {found}")

    expect_env("one setting per line", SELF_ENV_NEW, None)
    expect_env("several pairs on a line (the old shape)", SELF_ENV_OLD, "more than one NAME= pair")
    if len([p for p in check_env_example(SELF_ENV_OLD, SELF_ENV_NAMES) if "more than one NAME= pair" in p]) != 2:
        failures.append(".env.example the old shape: expected the two multi-pair lines (not the sentence that mentions SEND_EMAIL=true) to be reported")
    expect_env("a commented-out line with several pairs", "# API_HOST_PORT=5005  FILESERVER_HOST_PORT=8089\n", "line 1: API_HOST_PORT: more than one")
    expect_env("an uncommented line with several pairs", "API_HOST_PORT=5005 FILESERVER_HOST_PORT=8089\n", "more than one NAME= pair")
    expect_env("a pair first, then a comment on the same line is fine", "# API_HOST_PORT=5005   # SEND_EMAIL=true\n", None)
    expect_env("text after the value", "API_HOST_PORT=5005 and more\n", "trailing text after the value")
    expect_env("a trailing whitespace-then-# comment", "API_HOST_PORT=5005 # the port\n", None)
    expect_env("a quoted value with a space", 'USER_AGENT_STR="wa doc"   # a name with a space\n', None)
    expect_env("text after a quoted value", 'USER_AGENT_STR="wa doc" x\n', "text after the closing quote")
    expect_env("an unclosed quote", 'USER_AGENT_STR="wa doc\n', "a quote that is not closed")
    expect_env("a name twice", "# API_HOST_PORT=5005\nAPI_HOST_PORT=6000\n", "API_HOST_PORT appears twice (first on line 1)")
    expect_env("a name nobody reads", "# API_HOST_PORTT=5005\n", "API_HOST_PORTT is not a name")
    expect_env("an outside name is allowed", "# COMPOSE_BAKE=true\n", None, known=known_names(SELF_RUNBOOK, SELF_COMPOSE))
    expect_env("a name of the RUNBOOK and of compose is known", "# DATA_API_URL=x\n# API_CPUS=1\n# IMAGE_TAG=x\n# DOC_RS_TAG=x\n# PUBLIC_BACKEND_API_URL=x\n", None, known=known_names(SELF_RUNBOOK, SELF_COMPOSE))
    expect_env("a name neither knows", "# SOMETHING_ELSE=1\n", "SOMETHING_ELSE is not a name", known=known_names(SELF_RUNBOOK, SELF_COMPOSE))
    if check_demo(SELF_DEMO):
        failures.append(f"demo overlay: expected a pass, got {check_demo(SELF_DEMO)}")
    if not any("worker-apps must set" in p for p in check_demo(SELF_DEMO.replace("  worker-apps: {environment: {DOC_L10N_APPROVAL: \"${DOC_L10N_APPROVAL:-draft}\"}}\n", ""))):
        failures.append("demo overlay: a missing service is not reported")
    if not any("api must set" in p for p in check_demo(SELF_DEMO.replace("api: {environment: {DOC_L10N_APPROVAL: \"${DOC_L10N_APPROVAL:-draft}\"}}", "api: {environment: {DOC_L10N_APPROVAL: required}}"))):
        failures.append("demo overlay: a service that sets required is not reported")
    for f in failures:
        print("SELF-TEST FAILED:", f)
    if not failures:
        print(f"self-test ok ({cases} cases + the demo overlay + {env_cases} for .env.example + {review_cases} for review mode)")
    return 1 if failures else 0


def main(argv: list[str]) -> int:
    if "--self-test" in argv:
        return self_test()
    here = Path(__file__).resolve().parent.parent
    runbook = here / "docs" / "RUNBOOK.md"
    compose = here / "docker-compose.yml"
    env_example = here / ".env.example"
    args = iter(argv[1:])
    for a in args:
        if a == "--runbook":
            runbook = Path(next(args))
        elif a == "--compose":
            compose = Path(next(args))
        elif a == "--env-example":
            env_example = Path(next(args))
        else:
            print(__doc__)
            return 2
    problems = check(runbook.read_text(encoding="utf-8"), compose.read_text(encoding="utf-8"))
    demo = compose.parent / "docker-compose.demo.yml"
    if demo.exists():
        problems += check_demo(demo.read_text(encoding="utf-8"))
    else:
        problems.append(f"{demo.name} is missing: the demo opts in to draft there")
    problems += check_review_overlay_removed((compose.parent / "docker-compose.review.yml").exists())
    if env_example.exists():
        problems += check_env_example_review(env_example.read_text(encoding="utf-8"))
        problems += check_env_example(env_example.read_text(encoding="utf-8"), known_names(runbook.read_text(encoding="utf-8"), compose.read_text(encoding="utf-8")))
    else:
        problems.append(f"{env_example.name} is missing")
    for p in problems:
        print(p)
    rows = runbook_rows(runbook.read_text(encoding="utf-8"))
    if not problems:
        print(f"ok: {sum(len(n) for _, n, _ in rows)} names of the devops table in {len(rows)} rows are passed on by {compose.name}")
    return 1 if problems else 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv))
