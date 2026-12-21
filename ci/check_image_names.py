"""Check that the image names of docker-compose.yml are the repositories docker-publish.yml pushes.

    python3 ci/check_image_names.py [--compose docker-compose.yml] [--publish .github/workflows/docker-publish.yml]
    python3 ci/check_image_names.py --self-test

The `REPO_*` variables of the `env:` block of docker-publish.yml are the one source of truth for the Docker Hub names. A host that pulls (the deploy hook does; the host does not
build) asks Docker Hub for the name the compose file gives, so each `image:` of this project's own images must be one of those repositories, followed by the tag expression
`:${DOC_RS_TAG:-${IMAGE_TAG:-...}}`, and every repository must be used by a service. Standard library plus PyYAML; mypy --strict clean, no typing.Any.
"""

from __future__ import annotations

import re
import sys
from pathlib import Path

import yaml

TAG = re.compile(r"^(?P<name>[^:$]+):\$\{DOC_RS_TAG:-\$\{IMAGE_TAG:-[^}]+\}\}$")
OWN = "wycliffeassociates/doc-rs-"


def repos(publish_text: str) -> dict[str, str]:
    """The `REPO_*` entries of the top-level `env:` block of the publish workflow."""
    doc = yaml.safe_load(publish_text)
    env = doc.get("env") if isinstance(doc, dict) else None
    if not isinstance(env, dict):
        return {}
    return {str(k): str(v) for k, v in env.items() if str(k).startswith("REPO_")}


def check(compose_text: str, publish_text: str) -> list[str]:
    problems: list[str] = []
    published = repos(publish_text)
    if not published:
        return ["docker-publish.yml: no REPO_* variable in its env: block"]
    compose = yaml.safe_load(compose_text)
    services = compose.get("services") if isinstance(compose, dict) else None
    if not isinstance(services, dict):
        return ["docker-compose.yml: no services"]
    used: set[str] = set()
    for svc, body in services.items():
        image = body.get("image") if isinstance(body, dict) else None
        if not isinstance(image, str) or not image.startswith(OWN):
            continue
        m = TAG.match(image)
        if m is None:
            problems.append(f"compose: {svc} image {image!r} must be <repository>:${{DOC_RS_TAG:-${{IMAGE_TAG:-...}}}}")
            continue
        if m.group("name") not in published.values():
            problems.append(f"compose: {svc} image {m.group('name')!r} is not a repository docker-publish.yml pushes ({', '.join(sorted(published.values()))})")
        used.add(m.group("name"))
    for var, repo in sorted(published.items()):
        if repo not in used:
            problems.append(f"docker-publish.yml: {var} = {repo!r} is pushed but no service of docker-compose.yml uses that name")
    for var, repo in sorted(published.items()):
        if not repo.startswith(OWN):
            problems.append(f"docker-publish.yml: {var} = {repo!r} does not start with {OWN}")
    return problems


def self_test() -> int:
    tag = "${DOC_RS_TAG:-${IMAGE_TAG:-local}}"
    publish = "env:\n  REPO_CORE: wycliffeassociates/doc-rs-core\n  REPO_WORKER: wycliffeassociates/doc-rs-worker\njobs: {}\n"
    good = f"services:\n  api:\n    image: wycliffeassociates/doc-rs-core:{tag}\n  worker:\n    image: wycliffeassociates/doc-rs-worker:{tag}\n  worker-apps:\n    image: wycliffeassociates/doc-rs-worker:{tag}\n  valkey:\n    image: valkey/valkey:9.2.0-alpine\n"
    failures: list[str] = []

    def expect(label: str, compose: str, publish_text: str, fragment: str | None) -> None:
        found = check(compose, publish_text)
        if fragment is None and found:
            failures.append(f"{label}: expected no problem, got {found}")
        elif fragment is not None and not any(fragment in p for p in found):
            failures.append(f"{label}: expected a problem containing {fragment!r}, got {found}")

    expect("good", good, publish, None)
    expect("old local name", good.replace("wycliffeassociates/doc-rs-core", "doc-rs/core"), publish, "REPO_CORE")
    expect("a name that is not published", good.replace("doc-rs-worker:", "doc-rs-workers:", 1), publish, "is not a repository")
    expect("a repository no service uses", good, publish.replace("jobs: {}", "  REPO_GATEWAY: wycliffeassociates/doc-rs-gateway\njobs: {}"), "REPO_GATEWAY")
    expect("tag without the old name", good.replace(tag, "${DOC_RS_TAG:-local}", 1), publish, "must be <repository>")
    expect("another namespace", good, publish.replace("wycliffeassociates/doc-rs-core", "someone/doc-rs-core"), "does not start with")
    expect("no REPO_ variable", good, "env: {}\njobs: {}\n", "no REPO_*")
    for f in failures:
        print("SELF-TEST FAIL:", f)
    print("self-test:", "FAILED" if failures else "ok")
    return 1 if failures else 0


def main(argv: list[str]) -> int:
    if "--self-test" in argv:
        return self_test()
    compose = Path(argv[argv.index("--compose") + 1]) if "--compose" in argv else Path("docker-compose.yml")
    publish = Path(argv[argv.index("--publish") + 1]) if "--publish" in argv else Path(".github/workflows/docker-publish.yml")
    problems = check(compose.read_text(), publish.read_text())
    for p in problems:
        print(p)
    print("image names:", "FAILED" if problems else "ok")
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
