# DOC: the Rust platform

A complete DOC backend: a Rust shell and core with a job runner. The docx is written in-process by Rust, the PDF by Prince or WeasyPrint's command line run by the worker, and no Python service takes part. It runs in its own compose file behind DOC's own UI, and serves Passages and STET as two separate apps (their own services and front ends) next to DOC's document generation.

Why Rust, and a native process: the memory of 32-bit WebAssembly is capped at 4 GiB, and the number of resources one request can name can exceed what fits under such a bound, among other reasons. A request may name up to 800 resources (`DOC_JOBD_MAX_RESOURCES`, `docs/RUNBOOK.md`, "Every setting of the services"), and the PDF of the largest request the wizard builds (660 resources) peaks near 6.5 GB in the worker (`WORKER_MEM` in `docker-compose.yml` and `docs/RUNBOOK.md`). So the core runs as a native process.

DOC's Python platform is not in the tree. It is archived by the tag `platform-python-upstream-2026-12-14` (the tip of upstream's `doc-dev.walink.org`); the comparisons CI runs against DOC's own FastAPI + Celery stack use the tag `python-platform-ci-baseline` (the last commit of this build's history that carried it), which `bash ci/fetch-python-platform.sh` extracts into `python-platform/` (gitignored).

## Run it (shortest path)

```bash
git clone https://github.com/linearcombination-ai/DOC.git && cd DOC
docker compose up --build        # the first build compiles Rust and installs fonts and Prince, and takes a while; later builds use the layer cache
```

Until this change is merged, use the branch `rs-default` of the fork (`linearcombination-ai/DOC`): `git fetch origin rs-default && git switch rs-default`, then the second command.

No setting is needed. The queue store (Valkey) is protected by a password that the first start generates (48 random hex characters) and keeps in a volume, and every service reads it from there: no file in the repository holds one and nobody has to make one. To use your own, set `DOC_REDIS_PASSWORD` (or `DOC_REDIS_PASSWORD_FILE`, the path of a file that holds it) in `.env` or the environment; see "The queue store's password" in `docs/RUNBOOK.md`.

The page footer's "System version" shows the commit the images were built from when you build with `scripts/local-compose.sh` (same arguments as `docker compose`: `scripts/local-compose.sh build`, `scripts/local-compose.sh up --build`; `-dirty` is added when a tracked file has uncommitted changes). A plain `docker compose build` shows the placeholder `rs-build`; the one-line equivalent is `PUBLIC_DOC_VERSION=$(git rev-parse --short=8 HEAD) docker compose build`.

Open **http://localhost:8001** (DOC's own UI, built from DOC's own `frontend/Dockerfile`). The services answer on DOC's own ports: UI `:8001`, API `:5005`, generated files `:8089`.

Things to try, in this order:

1. **Make a document.** English, Jude (a short book), Unlocked Literal Bible + Translation Notes, *Generate File*. Watch the status text change ("Locating assets", "Provisioning asset files", "Parsing asset files"...). The link appears when it is done; the same file is also listed at http://localhost:8089 .
2. **Make the same document again** (a cache hit: it answers at once from the 30-minute cache), then change one option (a new document).
3. **PDF.** Choose PDF: the worker runs Prince itself (`docker compose logs worker` says which engine ran). A worker built with `--build-arg ALLOW_NO_PRINCE=1` uses WeasyPrint's command line instead, and the document's findings file says so. Prince's non-commercial licence puts its notice on the first page, exactly as in DOC's own image today.
4. **A bigger request**: two languages, by chapter, with Translation Words. The first request clones the repositories; later ones use the cache.
5. **Break it on purpose** (the point of the build): `docker compose kill -s KILL worker` while a document is in progress, then `docker compose start worker`; the job is picked up again and the document still arrives (a crash *inside* the container is restarted by the engine's policy by itself; `docker kill` counts as a manual stop). `docker compose stop worker` drains the running job first. `docker compose restart valkey`: the stack reconnects, queued work survives (append-only file).
6. **Look inside**: `curl localhost:5005/health/status`, `curl localhost:5005/metrics` (Prometheus text), `docker compose logs -f worker` (one JSON line per stage and attempt, with the request id the UI call carried), `docker stats`, `curl localhost:8089/<key>.findings.json` (what was left out, repaired or substituted, in words, next to each document).

Stop: `docker compose down` (keep documents, clones and queue) or `docker compose down -v` (remove them too).

Optional settings (environment or a `.env` file next to `docker-compose.yml`, see `.env.example`): `DATA_API_URL`, `ASSET_CACHING_PERIOD`, `SEND_EMAIL` with `SMTP_HOST`, `SMTP_PORT`, `SMTP_USER`, `SMTP_PASSWORD`, `FROM_EMAIL_ADDRESS`, `API_HOST_PORT`, `FRONTEND_HOST_PORT`, `FILESERVER_HOST_PORT`, `WORKER_MEM`, `WORKER_CONCURRENCY`. Every setting and what it does: `docs/RUNBOOK.md`.

## Rust on your own machine: a fresh clone

You need `rustup` (any recent one) and, for the stack, Docker. Nothing else. `rust-toolchain.toml` pins Rust **1.95.0**, the oldest version that builds the whole workspace (`rust-version = "1.95"`; the pinned scripture-kitchen v0.1.29 does not compile on 1.94 or older; CI job `workspace-minimum` proves it on every run). `doc-e2e` alone needs only **1.88** (its own `rust-version`). rustup installs the pinned 1.95.0 the first time you run cargo in this repository; 1.83, an older install, does not build the workspace. The Docker images build with 1.100.0 and do not read that file.

**The native end-to-end suite** (`crates/doc-e2e`) talks HTTP to a running stack and is its own cargo workspace: it needs no other setup, in particular not the kitchen checkout below.

```bash
docker compose up -d --wait                       # the stack (on the branch `rs-default` of the fork until it is merged: see the top); the first run builds the images

cargo e2e run --catalogue e2e-native/catalogue.json --concurrency 8             # all 406 catalogue entries; exit status 1 if any fails
cargo e2e run --catalogue e2e-native/catalogue.json -k test_bjz_reg_eph_lbo_1c_chapter   # one test: -k keeps the ids that contain the text
cargo e2e run --catalogue e2e-native/catalogue.json -k test_api.py --junit /tmp/j.xml --markdown /tmp/t.md   # one file, with reports
cargo e2e all66 --langs ceb,en --docx             # all 66 books (slow)
cargo e2e --help                                  # every option and default (--api, --files, --concurrency, --timeout ...)

docker compose down -v                            # when you are done
```

`cargo e2e ...` is an alias (`.cargo/config.toml`) for `cargo run --release --manifest-path crates/doc-e2e/Cargo.toml -- ...`; from inside `crates/doc-e2e/` the plain `cargo run --release -p doc-e2e -- ...` works too. The tool has its own `Cargo.lock` and `target/` under `crates/doc-e2e/`. `--concurrency` is how many tests run at once (default 16; 8 suits a laptop). The stack is expected at `http://localhost:5005` (API) and `http://localhost:8089` (files); `--api` and `--files` point it elsewhere. Why it is separate: a member of the main workspace makes cargo resolve every member first, including the gitignored path dependency on `_exp/kitchen`, and fail before compiling anything on a fresh clone.

**The whole workspace** (the shell, core and job runner: `cargo build`, `cargo test`, `cargo clippy --workspace`) also needs the scripture-kitchen checkout the Docker build clones. One line:

```bash
bash scripts/fetch-kitchen.sh                     # clones scripture-kitchen v0.1.29 (c1e01250) into _exp/kitchen (gitignored); re-run is safe
cargo check --workspace --all-targets --locked    # then any cargo command of docs/RUNBOOK.md
```

CI proves both on a clean checkout with only the pinned toolchain (commit marker `[e2e-fresh]`, jobs `e2e-fresh` and `workspace-minimum`).

## What is where

| Path | What |
|---|---|
| `docker-compose.yml` | the full system (redis-secret-init, valkey, api, worker, worker-apps, gateway, frontend, frontend-passages, frontend-stet: exactly these nine services, no Python service; the first makes the queue store's password and exits); limits, restart policies, health checks, stop grace periods |
| `docker-compose.e2e.yml` | override for the CI end-to-end runs (DOC's own tests in DOC's own image, pointed at the gateway) |
| `containers/` | `core.Dockerfile` (the Rust shell, core and job runner: one image, roles `api` and `worker`), its `worker` stage (the worker image: Prince, WeasyPrint's command (the only Python in any image, not DOC code), fonts), `gateway/` (nginx), `valkey.conf` |
| `crates/` | the Rust workspace: contract, core, adapters, job runner, the `doc-jobd` binary |
| `python/` | the **CI-only oracle**: the Python docx generator (`docx/`), `pdf_look.py`, `pdfcheck.py`, `tests/` (which also holds the tests of some CI scripts) and (in `ci/`) the goldens and `docx_compare.py`. The docx and the PDF are made in Rust (`crates/doc-docx`, `crates/doc-look`); nothing in `python/` is in any image or runs at runtime |
| `ci/` | scripts used by `.github/workflows/ci.yml`: wait for health, smoke test, operations scenarios, load generator, pass table, stats sampler, the comparisons with the oracles (`docx_compare.py`, `passages_lc.py`, `stet_lc.py`), the checks of the documents and of the compose file (`check_docs.py`, `check_compose_env.py`) |
| `e2e/`, `scripts/` | the pytest plugin that points DOC's tests at a URL, and the host-side scripts (the stack as plain processes: see "Run without Docker" in `docs/RUNBOOK.md`) |
| `docker-compose.demo.yml` | the demo overlay: shows machine-drafted words (`DOC_L10N_APPROVAL=draft`) |
| `docker-compose.ui-tests.yml`, and the compose file of the CI comparison image | test and CI only |
| `containers/redis-secret-init.sh` | the script of the one-shot service that makes the queue store's password |
| `frontend/`, `frontend-passages/`, `frontend-stet/`, `frontend-kit/` | DOC's own UI, the Passages UI, the STET UI, and the code the three share (the language picker, the findings note, review mode) |
| `data/`, `fixtures/` | the data the services read (STET word lists, Passages guides, HTML templates, the catalogue of strings) and the pinned inputs of the tests |
| `tests/`, `e2e-native/`, `e2e-ui/` | DOC's own pytest suite, the native suite's catalogue, and the Playwright tests of this build |
| `contract/` | the OpenAPI documents and the TypeScript types of the API |
| `bench/`, `results/` | the benchmark harnesses (CI marker `[bench]`) and the sample outputs the Rust tests read |
| `docs/RUNBOOK.md` | operating the containers |
| `docs/COMPARISON.md` | evidence tables: the P6 and P7 measurements, and the product decisions since |
| `docs/planning/` | the plans and records written while the platform was built, with an index (`docs/planning/README.md`); `README.p6.md` and `docs/planning/P7-PLAN.md` are there |

## Feedback items from the second round of testing

Ten items of feedback after trying this build; what was done for each and how to run it. The parts you can run yourself:

| Item | Where | Run it |
|---|---|---|
| 1. all 66 books, `ceb` + `en`, every resource type | `crates/doc-e2e/src/all66.rs` | stack up, then `cargo e2e all66 --langs ceb,en --docx` (slow: its own CI job, marker `[all66]`) |
| 4. native end-to-end suite | `crates/doc-e2e`, `e2e-native/catalogue.json` (DOC's `tests/e2e/doc` as data), `e2e/record_catalogue.py` (writes it) | stack up, then `cargo e2e run --catalogue e2e-native/catalogue.json --concurrency 8` (fresh clone: see "Rust on your own machine"); DOC's pytest stays runnable as the oracle (`docker-compose.e2e.yml`); CI job `e2e-native` compares the two tables |
| 2, 8, 9, 10. docx title page, blank page, running header, links | `crates/doc-docx` (the writer); `python/docx/` is its oracle, tests in `python/tests/`, checks in `ci/docx_check.py` | `python -m pytest python/tests`; `python ci/docx_check.py FILE.docx` on any docx; CI job `docx` runs ceb+en Luke with every resource type through the old and the new generator, and the new docx is compared with the current Python generator part by part (`ci/docx_compare.py`) |
| 3. chapter labels option removed | `frontend/src/routes/settings/` | the API field `use_chapter_labels` is still accepted (default `false`) |
| 6. DOC's Playwright tests, one command | `docker-compose.ui-tests.yml` | `docker compose -f docker-compose.yml -f docker-compose.ui-tests.yml --profile ui run --rm ui-tests` (Linux host networking; see the file) |
| 7. New Testament tab | `frontend/src/routes/books/+page.svelte`, test `frontend/tests/e2e/nt_tab_test.ts` | CI job `ui-layout` writes screenshots at 375, 640 and 1280 px |

Item 5 (semicolon-free TypeScript style) and the front-end side of item 6 are not part of this build.

## Feedback items from the third round of testing: items 11 and 12

| Item | Where | Run it |
|---|---|---|
| 11. no table of contents in the docx | `crates/doc-docx` (the writer), its oracle `python/docx/base_docx.py`, tests `python/tests/test_docx_items.py` | `python -m pytest python/tests`; CI job `docx` |
| 12. the PDF has the docx's look (indents of the notes and commentary blocks, fonts, sizes, spacing, header, footer) | `crates/doc-look` (writes the look HTML), `crates/doc-jobs/src/pipeline.rs` (`pdf_look_parts`); the oracles are `python/docx/style_table.py` (`css()`: one table, docx styles and PDF CSS) and `python/pdf_look.py`; setting `DOC_PDF_LOOK` (`docx` default, `doc` = the old PDF; compose does not pass it, so it needs an override file: `docs/RUNBOOK.md`, "Every setting of the services") | `python -m pytest python/tests`; CI job `pdf-look` (marker `[pdf]`): ceb and en Luke, docx + PDF by WeasyPrint and by Prince, `python/pdfcheck.py` reads indents, sizes, bold and fonts from the PDF's glyphs and compares them with the docx's own styles; the files and page images are the artifact `pdf-look` |

What was done, the evidence and what has no PDF equivalent: `docs/planning/FEEDBACK-ROUND-3.md`.

## Evidence

CI runs as the workflow `CI` (`.github/workflows/ci.yml`): images are built on the runner (never pushed), the stack is brought up with `docker compose`, and DOC's own tests run against it next to the same tests on DOC's FastAPI + Celery stack, in the same run:

The images are published by `.github/workflows/docker-publish.yml` only after this workflow has succeeded on the same commit (CI runs on a push to any branch and on every pull request; a push does not start the publish, the completion of its CI run does, for any branch; a tag or a manual run is checked against the CI result of its commit; every publish, of a branch or of a version tag, moves `latest`; a newer publish of a branch cancels the older one of the same branch that is still running); see `docs/RUNBOOK.md`, Publishing and Branch protection.

The numbers are as of the runs listed below (2026-11-26), before STET and Passages were served and before several later decisions; the latest numbers are in the runs of the CI jobs `e2e-api-rs`, `e2e-ui-rs`, `e2e-ui-doc` and `e2e-native-report`.

| DOC's own tests | this build, as of 2026-11-26 | DOC's FastAPI stack |
|---|---|---|
| `tests/e2e/doc` (pytest, 466 test cases in that run, DOC's CI marker expression; the native catalogue `e2e-native/catalogue.json` lists 406 entries, which is not the same list) | **334 passed, 0 failed, 132 skipped** | 334 / 0 / 132 (0 tests differ) |
| Playwright `frontend/tests/e2e/doc_test_*.ts` (28) | 17 passed, 1 failed, 10 skipped (the one failure is the Amharic book name, below) | 18 / 0 / 10 |

Runs: API tests https://github.com/linearcombination-ai/DOC/actions/runs/45740243168 ; UI tests https://github.com/linearcombination-ai/DOC/actions/runs/45741220207 and the proof for the one UI difference https://github.com/linearcombination-ai/DOC/actions/runs/45744743681 ; the final run with every job https://github.com/linearcombination-ai/DOC/actions/runs/45746933784 ; operations https://github.com/linearcombination-ai/DOC/actions/runs/45744949895 (SIGTERM drain, a crashed worker, API and Python service, Valkey restart, 24 documents at once, rollback to another image tag, a 10-minute soak with 600 requests: all pass). The one UI difference of those runs was a decision, not a defect: DOC normalises the Amharic book name `2ኛ ቆሮንቶስ` to `2 ኛ ቆሮንቶስ` and its own test reads that; the standing rule keeps the name as the translators wrote it. The copy of that test in this tree (`frontend/tests/e2e/doc_test_1.ts`) now expects the name as written, and the copy that DOC's own stack runs keeps the spaced name (`ci/doc_test_1.doc-baseline.ts`). A product image does not accept `DOC_BOOK_NAME_RULE=doc`. Every number (image sizes, build and CI times, memory per container) is in `docs/COMPARISON.md`.

## Checked by hand, and what was not

The Word files of DOC, STET and Passages were opened and checked by hand in Word 2013 for Windows and in LibreOffice, and the pages and HTML in browsers. The product owner's developer also ran the whole stack with `docker compose up` on a Mac with Docker Desktop. CI does not open Word; it reads the files' XML and compares them with the oracles (jobs `docx`, `pdf-look`, `passages-lc`, `stet-lc`). Not checked: Word on other versions or platforms, arm64 images, Docker Desktop on Windows, a container reaching its memory limit, a native speaker's review of the machine-drafted labels, and the first publish of the images to Docker Hub (the list in `docs/COMPARISON.md`, "What was not done"). Prince runs in its non-commercial mode, as DOC's image does.

STET and Passages (`docs/planning/STET-PASSAGES-SEAMS.md`) are served by this stack by default (`docs/RUNBOOK.md`, "The two app kinds"). The tables above are DOC's own tests (`tests/e2e/doc`); the apps' comparisons with the Python platform are the CI jobs `passages-lc`, `stet-lc` and `bench-apps` and the table "Measured: STET and Passages" in `docs/RUNBOOK.md`.

## Docx and PDF: no Python service, no engine switch; rollback is the image tag

The docx is made by the Rust writer **in-process** in the worker (`crates/doc-docx`; there is no variable to choose another engine), the PDF by Prince or by the
`weasyprint` command, run by the worker itself from the HTML that `crates/doc-look` writes (the docx's style table as CSS). `docker compose up` starts exactly
`valkey`, `api`, `worker`, `worker-apps`, `gateway`, `frontend`, `frontend-passages` and `frontend-stet` (and `redis-secret-init`, which runs once and exits); no Python process of DOC runs anywhere.

**WeasyPrint is the only Python in any production image, and it is not DOC code**: a pip package in a venv (`/opt/weasyprint`) in the worker image, called as the command
`weasyprint` (the PDF fallback when Prince is missing or fails), plus the `python3` it needs. The API image has no Python at all. No file of DOC's Python (`python/`) is copied
into any image (`containers/core.Dockerfile.dockerignore` does not list it). CI proves all of this on the default stack (`ci/default-engine-proof.sh`: the eight running services, the
docx written by the core, the PDF by Prince run directly, no Python process, `weasyprint --version` works in the worker, no `python/docx` or `gen_docx.py` in the images).

**Rollback** is the previous image tag, nothing else (same volumes, same Valkey; the `ops` scenario `rollback` proves it):

```
DOC_RS_TAG=<previous tag> docker compose up -d --no-build api worker
```

**The Python generator is the CI-only oracle** (`python/docx`, `python/tests`, `python/pdfcheck.py`, `python/pdf_look.py`, the goldens in `ci/`). How CI compares: the jobs that make docx
files start the worker with `DOC_JOBD_DUMP_PARTS=1`, which writes beside every `<key>.docx` a `<key>.docx-job.json` (`{"book_name","title1","title2","year","parts"}`: exactly the
writer's inputs; PDF jobs also keep `<key>.parts.json` and `<key>.look-parts.json`). CI then copies the output volume's `*.docx-job.json` and `*.docx` out and runs

```
python3 ci/docx_compare.py OUTPUT_DIR --min N     # gen_docx.build() on each job, compared PART BY PART with the served docx (names, order, bytes); exit 1 on any difference
```

(standard library only). Locally: start the stack with `DOC_JOBD_DUMP_PARTS=1`, copy the files out of the `doc-rs_output` volume (`docker run --rm -v doc-rs_output:/o:ro -v "$PWD/jobs:/out" alpine
sh -c 'cp /o/*.docx-job.json /o/*.docx /out/'`) and run the command above. `python -m pytest python/tests` and `python3 -I ci/docx_golden.py --check` / `ci/look_golden.py --check` need no stack
(the PDF look tests need `weasyprint` importable). The PDF's HTML is compared by `ci/pdf_look_check.py` (job `pdf-look`).

**`DOC_JOBD_FIXED_CLOCK_UNIX`** is a test hook: seconds since the epoch; the generated documents' "generated on" time and copyright year read it instead of the system clock. Never set it in production.
