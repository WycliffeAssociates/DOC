# Runbook: `doc-jobd`

For whoever is on call. Everything here was exercised by the test suite or the commands in `README.md` unless it says
**not exercised**. Paths are relative to the repository root; `redis-cli` can be `valkey-cli` (same protocol).

## 0. The container deployment

Everything in sections 1 to 8 below describes `doc-jobd` itself and still holds; this section is how it runs as a stack of containers from
`docker-compose.yml` (compose project name `doc-rs`). Evidence tags as in `COMPARISON.md`; what CI ran is in its "Docker and CI" section.

```
browser -> :8001 gateway (UI edge) --> frontend           (DOC's own SvelteKit image, built from frontend/Dockerfile unchanged; the pages carry this build's changes)
                                   --> frontend-passages  (/passages)      --> frontend-stet  (/stet)
        -> :5005 gateway --> api:8081     (doc-jobd, DOC_JOBD_ROLE=api)        :8089 gateway --> output volume (read-only, DOC's file URLs)
api, worker <--> valkey:6379 (AOF everysec, noeviction, volume valkey-data)
worker-apps (doc-jobd, DOC_JOBD_ROLE=worker, DOC_JOBD_KINDS=stet.docx,passages.docx): the same image, the STET and Passages documents only
worker (doc-jobd, DOC_JOBD_ROLE=worker) --> git clones (volume assets) --> core child process --> docx: the Rust writer (doc-docx), in the worker process
                                                                                            --> PDF: Prince, or WeasyPrint's command line, run by the worker (own process group)
   (no Python service, no engine switch: the docx is always the in-process Rust writer. The only Python in any image is WeasyPrint, a pip package in a venv
    in the worker image, run as the command `weasyprint`: it is not DOC code. The Python generator python/docx is a CI-only oracle and is in no image.)
redis-secret-init (runs once per `up`, then exits) --> volume redis-secret: the queue store's password, read-only for valkey, api, worker, worker-apps
volumes: output (/app/document_output, shared by api, worker and gateway), assets (git clones: the 30-minute cache), valkey-data, redis-secret (the queue store's password)
```

| Service | Image | Memory limit | CPUs | Restart | Stop grace | Health check |
|---|---|---|---|---|---|---|
| `valkey` | `valkey/valkey:9.2.0-alpine` | 256 MB | 1 | unless-stopped | 20 s | `valkey-cli ping` (password read from the file in the volume) |
| `redis-secret-init` | `valkey/valkey:9.2.0-alpine` (the same image; its script is `containers/redis-secret-init.sh`) | 32 MB | 0.5 | not restarted: runs once and exits | default | none (the services that need the password start when it has exited with 0) |
| `api` | `wycliffeassociates/doc-rs-core` (Rust, 187 MB; no Python at all) | 768 MB | 1 | unless-stopped | 30 s | `GET /health/status` |
| `worker` | `wycliffeassociates/doc-rs-worker` (the core image, role `worker`, plus Prince 16.1, WeasyPrint's command and the fonts: the `worker` stage of `core.Dockerfile`) | 8 GB | 2 | unless-stopped | 180 s | `GET :8082/health/status` |
| `gateway` | `wycliffeassociates/doc-rs-gateway` (nginx unprivileged) | 128 MB | 0.5 | unless-stopped | default | `/gateway/health` on both ports |
| `worker-apps` | `wycliffeassociates/doc-rs-worker` (the same image as `worker`; it claims only the `stet.docx` and `passages.docx` jobs) | 2 GB | 1 | unless-stopped | 180 s | `GET :8082/health/status` |
| `frontend` | `wycliffeassociates/doc-rs-frontend` (DOC's) | 384 MB | 1 | unless-stopped | default | `GET /health` |
| `frontend-passages` | `wycliffeassociates/doc-rs-frontend-passages` (the Passages UI) | 384 MB | 1 | unless-stopped | default | `GET /passages` on :8001 (inside the container) |
| `frontend-stet` | `wycliffeassociates/doc-rs-frontend-stet` (the STET UI) | 384 MB | 1 | unless-stopped | default | `GET /stet` on :8002 (inside the container) |

All limits can be overridden by environment variables (`.env.example`). The api and worker containers run as uid 10001 (non-root), the Passages and STET front ends as uid 1000, the gateway is nginx-unprivileged; DOC's own front end is built from DOC's own `frontend/Dockerfile` and keeps its own user (root: pm2 and nginx);
`init: true` gives every container a reaper. Only 8001, 5005 and 8089 are published.

**Commands** (from the repository root):

| Task | Command |
|---|---|
| Start, building what is missing | `docker compose up --build -d` (wait for `docker compose ps` to show every service healthy; about 30 s after the images exist) |
| State, health | `docker compose ps`; `curl localhost:5005/health/status` (API and queue), `curl localhost:5005/metrics` |
| Logs of one service, one request | `docker compose logs -f worker`; `docker compose logs worker \| grep '"request_id":"<id>"'` (the docx is written by the core inside the worker: its lines are in the worker's log) |
| More workers | `docker compose up -d --scale worker=3` (each one claims jobs from the same queue; a PDF engine runs inside each worker, so size `WORKER_MEM` for WeasyPrint's peak, about 1 GB on the largest requests) |
| Graceful stop of one service | `docker compose stop worker` (SIGTERM: the running jobs finish for up to 120 s, then are handed back to the queue; exit code 0) |
| Everything down, data kept / removed | `docker compose down` / `docker compose down -v` |
| Roll the application back (the only rollback: there is no engine environment variable any more) | roll back the image tag: `docker tag wycliffeassociates/doc-rs-core:<good tag> wycliffeassociates/doc-rs-core:rollback && docker tag wycliffeassociates/doc-rs-worker:<good tag> wycliffeassociates/doc-rs-worker:rollback && DOC_RS_TAG=rollback docker compose up -d --no-build api worker` (same volumes, same Valkey: earlier documents are still served and queued jobs survive); `DOC_RS_TAG=<normal tag> docker compose up -d --no-build api worker` goes back. The gateway resolves the API container's address when a request comes (Docker's resolver, the answer kept for 10 seconds), so a recreated API container with another address is reached without a gateway restart; the `ops` scenario `recreate` proves it |
| Look inside Valkey | `docker compose exec valkey sh -c 'REDISCLI_AUTH="$(cat /secrets/redis_password_in_use)" valkey-cli'` (keys under `docjobs:`; the password is read from the file, so it is not typed or shown) |
| Change the queue store's password | set `DOC_REDIS_PASSWORD` (or `DOC_REDIS_PASSWORD_FILE`), or delete the generated one, then restart the stack: see "The queue store's password" below |

**What the engine does by itself (RAN in CI, `ops` job; numbers in `COMPARISON.md`):** a crash inside a container (an out-of-memory kill, a segfault) is
restarted by `restart: unless-stopped` and the interrupted job is recovered (stalled-job path, a retry); `docker kill` and `docker stop` are *manual stops*
and are **not** restarted (start the service again); Valkey restarts with its append-only file and queued, running and finished jobs are intact; the API
answers a typed 503 while Valkey is away and recovers without a restart. A PDF request that Prince cannot make (missing, crashed, hung) is made with
WeasyPrint and the document's findings file (`<key>.findings.json`) carries `pdf_engine_fallback`.

**Prince and its licence.** The `worker` image installs the Prince `.deb` exactly as DOC's own Dockerfile does (same version, same source). There is no licence
file, so Prince runs in its non-commercial mode and puts its notice on the first page, as DOC's PDFs do today. The `.deb` is the one for the image's own architecture (x86_64 and arm64, each checked against a pinned SHA-256). If it cannot be downloaded, or there is none for the architecture, the build stops; `--build-arg ALLOW_NO_PRINCE=1` builds a worker that makes its PDFs with WeasyPrint and says so in the findings file. No commercial licence will be bought, so PDFs carry Prince's notice on the first page.

**Not exercised in containers:** a container hitting its memory limit (the engine's OOM kill), CPU throttling, multi-host, arm64 images (CI built
x86_64 only), registry pushes, image scanning.

## 0b. Deployment settings: what controls what (the demo and the production)

`docker compose -f docker-compose.yml -f docker-compose.demo.yml up -d` at the repository root is the **demo** deployment (the base file alone is what a production deployment uses). The demo overlay opts in to the settings a demonstration is given; the settings below are the only ones that
decide what a visitor sees. Nothing here is a URL or request switch: a visitor cannot change any of it.

| Setting | Demo (`docker-compose.demo.yml`) | Compose default and production | What it controls |
|---|---|---|---|
| `DOC_L10N_APPROVAL` | `draft` (set by `docker-compose.demo.yml`) | **`required`** (the default of `docker-compose.yml`) | Whether machine-drafted words are used. `draft`: the words DOC adds (headings, "Chapter", resource type names, notices, the words of the web pages) are read from the drafts in 37 languages when no approved text exists. Every document made this way is **marked as machine-drafted**: the info finding `labels_used_draft` (shown in the findings note of the result page and in `<key>.findings.json`, in the page's language), its own cache key (`_l<8 hex>`, so it never replaces an approved document), and the web pages show a draft only in this mode. `required`: approved text only; a language without approved text falls back to English, with the finding `labels_fell_back`. Never drafted in either mode: Bible text, translation resources, and the seven Bible version names (`ayt`, `tbi`, `nav`, `blv`, `bpb`, `f10`, `cuv`) (`docs/L10N.md`, "What is machine-drafted"). The code's own default is `required`; CI sets `required` for every job that compares with DOC. **To go to production: `DOC_L10N_APPROVAL=required` in `.env` (or the environment) and `docker compose up -d`; compose restarts the services whose environment changed and nothing is rebuilt.** |
| `DOC_FINDINGS` | `on` | `on` | Whether findings about each document's source text are collected: `on` writes `<key>.findings.json` (DOC, Passages and STET), the result page shows it, and a DOC Bible document carries a short note at the start of each chapter whose source text has a problem a reader can see. `off`: none of it, and the documents are byte for byte what they were before the setting. The API and every worker must agree (it is part of the cache key: an `off` document has the suffix `_nf`). They are where a source defect (DOC repairs no USFM), a fallback language, a draft label set and a skipped resource are reported (the table in section 2 and "Findings: the setting, the file and the notes in the document"). Not a per-request or per-page switch. |
| `DOC_PASSAGES_MODE`, `DOC_STET_MODE` | unset: the corrected text set | the same | Which text flags Passages and STET use (section 1, "The two app kinds"). |
| `DOC_SHELL_MODE` | `fixed` | `fixed` | The only mode of a product image. |
| `DOC_BOOK_NAME_RULE` | `written` | `written` | Book names exactly as the source writes them, in the book list and in every document; when a source's `\h` is entirely upper case and its `\toc1` or `\toc2` is the same word ignoring case but not entirely upper case, that `\toc` spelling is the name (an info finding says so). `doc` (DOC's normalisation) is refused by a product image. |
| `DOC_PDF_ENGINE` | `auto` | `auto` | Which engine makes a PDF (the request's `use_prince` picks Prince or WeasyPrint). |
| `DOC_RS_TAG` | `local` | the release tag | Which image tag the services run; also the rollback. |
| Request options of the DOC page | the page's checkboxes | the same | Layout and content of one document (TN and TQ are one column always: there is no column setting). Each is part of the document's key. |

What is **not** a setting: USFM is not repaired; Translation Notes and Questions are single-column; a product image has one behaviour for the text flags and the book names. Changing a deployment setting changes which documents are made from then on; documents already made keep their key and file.

**The demo compose file and review mode.** The demo compose file shows drafts to everyone and makes documents with drafted labels; review mode shows drafts only in a review session and leaves `DOC_L10N_APPROVAL` alone (see "Review mode" below).

## 1. What runs

One binary, `doc-jobd`, with a role (`DOC_JOBD_ROLE`): `all` (API and worker, the default), `api` or `worker`. The API
accepts requests and enqueues; workers run the jobs; they meet only in Redis (or Valkey). Any process can be restarted,
scaled or killed without the others noticing. A worker runs, per job: *locate* (catalog) -> *provision* (git clones, one
per repository across all workers) -> *core* (parse and assemble, in a killable child process) -> *docx* (the Rust
writer, `doc-docx`, in the worker process) or *html* -> placement of the file in the output directory -> the optional *email*.

```
client -> [API] -> Redis stream -> [worker] -> catalog, git, core child, docx writer (in process) -> output dir -> fileserver
                       ^ counters, leases, email records, process registry
```

### The repository cache and the clone lock

Repositories are cloned into the `assets` volume, one directory per repository URL: `v-<id>/` working trees, a `current` symlink to the live one,
and a lock file `<key>.lock` beside it. A clone goes into `tmp-<id>/` and is renamed to `v-<id>/` only when git has finished and the tree is
complete; `current` is then switched with one atomic rename. A reader follows `current`, so an unfinished clone is not served, whatever happens
to the process cloning it.

The processes that share the volume (api, workers, the shell, containers on one host) do not clone the same repository at once. Before a clone a
process takes an advisory file lock (`flock`) on `<key>.lock`: the one that gets it clones, the others wait (the log says so), then find the
finished copy and use it. The kernel releases the lock when its holder dies (kill, out of memory, container stop), so a crash costs no waiting
time; the next process takes the lock, removes the dead one's unfinished `tmp-*` directory and clones again. Nothing about the lock is stored in
Redis.

What it needs: the processes must see the same `assets` directory on one host (a named volume or a bind mount; both are what the compose files
use). A cache on a network file system (NFS) is not what the lock is designed for: file locks there depend on the server, and a lost lock
means a duplicate clone, not a wrong copy (the atomic rename still holds). If a process waits longer than `DOC_SHELL_CLONE_LOCK_WAIT_SECS`
(above the longest a holder takes, `fetch_ceiling`), it logs that and clones itself.

### The two app kinds: Passages and STET (stages 1 to 8 of the conversion)

**What they are.** Two small applications of DOC, each a document request that ends in a Word table document: *Passages* (the Reviewer's Guide survey: pairs of verse passages of two
languages side by side) and *STET* (the Spiritual Terms Evaluation Tool: a word list of a source language with each reference's verse text in the source and the target
language, a column to tick). On this stack both are served by Rust, from the same image as DOC's own service, and **by default**: nothing has to be switched on.

| | Passages | STET |
|---|---|---|
| API routes (the gateway, port 5005) | `POST /passages/document_docx`, `GET /passages/task_status/{id}`, the Reviewer's Guide survey routes, `GET /passages/stet_verse_list/{lang}` | `GET /stet/source_languages` (header `x-is-production`), `GET /stet/target_languages/{lang0}`, `POST /stet/documents_docx`, `GET /stet/task_status/{id}` |
| job kind | `passages.docx` | `stet.docx` |
| UI (the gateway, port 8001) | `frontend-passages`: `/passages`, assets `/_passages_app/` | `frontend-stet`: `/stet`, assets `/_stet_app/` |
| service crate / package | `doc-passages-svc`, `frontend-passages` | `doc-stet-svc`, `frontend-stet` |
| output | `passages_<key>.docx` (the task's result is the document request key) | `<key>.docx` (the key already holds `_stet_`) |
| data read at run time | the Reviewer's Guide files, `DOC_PASSAGES_DIR` (`/app/data/passages`) | the 13 word-list files, `DOC_STET_DIR` (`/app/data/stet`; `stet_<lang>.docx`) |

**The lane.** `api` accepts and enqueues (`/passages/...`, `/stet/...` are mounted by the same `doc-jobd` process as DOC's routes). `worker` serves DOC's kinds
(`DOC_JOBD_KINDS=docx,html`; a process that sets nothing serves these only) and `worker-apps` serves `stet.docx,passages.docx`, each with its own memory limit and CPU share
(`WORKER_MEM` 8g and 2.0 CPUs; `WORKER_APPS_MEM` 2g and 1.0 CPU, `WORKER_APPS_CONCURRENCY` 2). The queue has one stream per lane: DOC's kinds on `<ns>:stream`, each kind with a
dot in its name on `<ns>:stream:<kind>`; a worker reads only the streams of its kinds, so it never claims a job it must hand back, a runaway app job cannot take DOC's worker
down, and DOC's PDF (8 GB) never shares a limit with a table of a few hundred kilobytes. An unknown kind name is a start-up error. If `worker-apps` is stopped, DOC's documents are
unaffected (the `ops` scenario `apps`), and app jobs wait in their stream until it is back (the `ops` scenario `appkill` kills it mid-job, twice, and both documents arrive).

**Text sets (`fixed`), one setting per app, read once at start; the api and the worker must agree** (the api derives the document key from the flags; the compose file gives
both the same environment).

| Variable | Default | Meaning |
|---|---|---|
| `DOC_PASSAGES_MODE` | `fixed` | Unset or `fixed`: **the product's set** (the product call: Passages never drops, reorders, glues together or inserts source text: `middle_chapters`, `headings_apart`, `tight_word_markup`, `tight_notes`, `numeric_verse_sort`, and the bridge text under every member). A product image accepts no other value and refuses it at start with a message that says so (status 2). |
| `DOC_STET_MODE` | unset | Unset: **the product's set** (the product call: STET never drops, glues together or inserts source text): the six text flags `accumulate_verses`, `spaced_flat_text`, `headings_apart`, `tight_word_markup`, `tight_notes`, `lenient_verse_grammar`, plus `bridge_aware_lookup` and `bullet_styles` (rounds 8 and 9) and the four reading flags (decision of 2026-12-10): `badge_counts_references` (the occurrence badge counts references on both sides, and a note marker `(*)`, `(**)`, `(***)` is not part of a reference's identity), `localize_any_tail` (any run of asterisks in parentheses after a verse, a range or a list is a note marker, and the reference has the language's book name), `skip_suspect_rows` (a completely empty row of the source table is skipped and an `info` finding `source_row_empty` names its row; a probable header row is kept and a `warning` finding `source_header_row` names it), `heading_separator` (the words of a heading are joined with a comma and a space: `love, loved`). So every flag is on, and `fixed` is the same set. The STET job also reads each language's book list in the corrected mode: one bad repository is a finding and the language still gets its list. |

A document's key (and so its file name and its cache entry) carries a suffix of the flags that are set, so documents made under different flag sets never replace
each other. A wrong value prints every problem and exits with status 2 (`doc-jobd check-config`), like every other setting. The 13 STET word lists and the language strings are
in the image; adding a language means adding its file and its strings (`crates/doc-stet/src/strings.rs`, generated from DOC's table by `ci/gen_stet_tables.py`).

**Memory and metrics.** `worker-apps` has its own `doc_worker_up{worker=...}` and `doc_worker_memory_peak_bytes{worker=...}` series (compare with `WORKER_APPS_MEM`: a STET document
of the full word list is a few hundred kilobytes of XML; the peak is the clones of two languages' repositories and the USFM parse, measured by `bench/bench_apps.py`).
`doc_request_resources{kind="stet.docx"|"passages.docx"}` says how heavy the requests are, `doc_cache_hits_total{kind="document"}` the repeats served from the stored document
(a repeated request returns the same key), and the failure counters of section 6 count app jobs too (`doc_job_failures_total` by `code`; a job whose language has no STET
strings or no USFM resource fails permanently with a message that names the language). `GET /health/status` lists `worker-apps` among `processes`.

**Running it.** `docker compose up -d` at the repository root starts `valkey api worker worker-apps gateway frontend frontend-passages frontend-stet` (and `redis-secret-init`, which runs once and exits); open `http://localhost:8001/passages`
and `/stet` (the gateway edge), the API answers on port 5005. DOC's own frontend image still contains its Passages and STET pages, but the gateway never routes to
them: `/passages`, `/stet`, `/_passages_app/` and `/_stet_app/` go to their own packages and everything else to DOC's frontend. The apps' own text repairs (the modes below, which are not about USFM) are on by default (the product call).
DOC repairs no USFM in any mode: a defect in the source is a finding of the document (`docs/L10N.md`, "Findings of the source text"); there is no setting that turns a repair on.

**Fonts of non-Latin text** (STET target languages, Passages): a run of Gujarati, Devanagari, Arabic, ... names a face Word has for the script in every font slot (`doc-docx`
`script.rs`; `docs/STET-LOOK-AND-SCRIPTS.md`). The same mechanism is in DOC's own documents since stage 8.

### Cache keys and label languages (l10n stage 3)

A document whose labels are not English has `_l<8 hex>` appended to its cache key per distinct label set (the catalog version of the approved text used); English and unapproved languages have the key they always had.
After approving or changing a label, the matching documents get a new key and are rebuilt once; nothing needs flushing. A fallback is an info finding `labels_fell_back` in the job's findings. See `docs/L10N.md`.

### Cache keys of documents (the key hashes only what the platform has)

The cache key of a document is `<slug>_<12 hex>` over the resources and the settings of this platform (the layout, the strategy, `generate_docx`, the `show_*` options, `use_chapter_labels`, `use_prince`, and `tw_mode` when Translation Words come with their definitions). It does not hash a field the platform does not have: `limit_words` (ignored, so a request that still carries it has the key of the request without it) and the two column note settings `use_two_column_layout_for_tn_notes` / `use_two_column_layout_for_tq_notes` (refused, so no request carries them). Earlier versions hashed these three as constants, so that the key matched the one of the Python product, and before that `limit_words` for a request with Translation Words; that equality is not kept any more.
**Once, at the version that removes the constants, the cache key of every document changes** (the first key above, for example, was `en_ulb_mat_51e0ec31fcf6` and is `en_ulb_mat_304e15909aa8`). Every cached document is made again once after the deploy, on its first request; the old entries are not served any more and expire on their own, so nothing needs flushing. The key of the Python product is not the key of this platform.

## 2. Configuration (validated at start)

Every setting is read once, at start. A wrong value makes the process print **every** problem and exit with status 2
before it binds a port or touches Redis (`doc-jobd check-config` does only that: it prints a summary with secrets
redacted, status 0, or the problems, status 2). DOC's own names are kept where DOC has them.

### For devops: the variables a deployment supplies

The names DOC's Python product reads from the environment arrive here **under the same names** (from the audit of 2026-12-10); the new ones are marked.
Compose passes a container only the names listed under its `environment:`, so each name below is listed there, and `python3 ci/check_compose_env.py` (job `static` of the workflow) fails when a name of this
table is not. "Reaches" says where a name goes: `container` = into the services' environment (the workers only for the email names), `compose` = read by `docker-compose.yml` itself (image tag, ports, limits), `image` = baked into the image at build time and deliberately **not** passed by compose.
A blank value counts as unset: the code's default applies.

| Variable | Reaches | Required | Default | Purpose |
|---|---|---|---|---|
| `DATA_API_URL` | container | yes in the code; compose supplies the production URL | `https://api.bibleineverylanguage.org/v1/graphql` | GraphQL data API (the catalogue of repositories) |
| `BACKEND_CORS_ORIGINS` | container | production: yes | `["http://localhost:8001","http://127.0.0.1:8001"]` | JSON array of the browser origins the API allows |
| `PUBLIC_BACKEND_API_URL` | container | production: yes | `http://localhost:5005` | API address the browser calls (read by the three frontends at run time) |
| `PUBLIC_FILE_SERVER_URL` | container | production: yes | `http://localhost:8089` | address of the generated documents (the browser calls it) |
| `SEND_EMAIL` | container | no | `false` | master switch for emailing documents (workers) |
| `SMTP_HOST` | container | if `SEND_EMAIL=true` | `localhost` | SMTP server |
| `SMTP_PORT` | container | no | `587` | SMTP port (465 with `SMTP_TLS=tls`) |
| `SMTP_TLS` (new) | container | no | `starttls` | `none`, `starttls` or `tls`; a login over `none` is refused at start. The old product always used STARTTLS |
| `FROM_EMAIL_ADDRESS` | container | if `SEND_EMAIL=true` | `foo@example.com` | sender address, and the SMTP login name when `SMTP_PASSWORD` is set and `SMTP_USER` is not (the old product's way) |
| `SMTP_USER` (new) | container | no | the value of `FROM_EMAIL_ADDRESS` when a password is set, else none | SMTP login name, only for a server whose login is not the sender's address |
| `SMTP_PASSWORD` | container | if the server needs a login | none | SMTP password; **secret** |
| `EMAIL_SEND_SUBJECT` | container | no | `Your document` | subject of the email (workers) |
| `ASSET_CACHING_PERIOD` | container | no | `30` | minutes a generated document and a repository copy are reused |
| `ASSET_CACHING_ENABLED` | container | no | `true` | `false` = nothing is reused (the same as a period of 0); `true` or blank keeps the period |
| `USER_AGENT_STR` | container | no | `wa-doc` | `User-Agent` sent to the data API and the git hosts (Cloudflare) |
| `X_REQUESTED_WITH_VALUE` | container | no | `WA-Tool-Doc` | `X-Requested-With` sent to the data API and the git hosts (Cloudflare) |
| `DATA_API_CACHE_TTL_SECONDS` | container | no | `180` | seconds the catalogue is kept |
| `DOC_JOBD_REDIS_URL` | container | no | `redis://valkey:6379/0` (the bundled `valkey` service) | queue store (Valkey or Redis); credentials go in `DOC_REDIS_PASSWORD[_FILE]` and, for a named user, `DOC_REDIS_USERNAME` (the next three rows; this compose file reads `DOC_REDIS_PASSWORD` and `DOC_REDIS_PASSWORD_FILE` itself and gives the services the password through a file) |
| `DOC_REDIS_PASSWORD` | container | no | generated: the first start makes 48 random hex characters and keeps them in the `redis-secret` volume (no shipped file holds a password, and nothing needs setting) | replaces the generated password of the queue store: the bundled `valkey` is started with it (`requirepass`, `protected-mode yes`) and the API and the workers send it. With `DOC_JOBD_REDIS_URL` naming another server, it is that server's password. See "The queue store's password" below |
| `DOC_REDIS_PASSWORD_FILE` | compose | no | none | the path, on the host, of a file that holds the password (the same replacement as `DOC_REDIS_PASSWORD`, which wins when both are set); compose mounts it read-only into `redis-secret-init` only |
| `DOC_REDIS_USERNAME` | container | no | none (the default user) | the user name the API and the workers log in to the queue store with, for another server (`DOC_JOBD_REDIS_URL`) whose login is a named ACL user. Leave it unset with the bundled `valkey`, which has only the default user: with a name set the services are refused there and wait in "cannot reach Redis; retrying" |
| `DOC_L10N_APPROVAL` (new) | container | no | compose `required` (also the code's), the demo overlay `docker-compose.demo.yml` sets `draft` | whether machine-drafted words are used; `draft` marks every document as machine-drafted. Only the demo opts in |
| `DOC_FINDINGS` (new) | container | no | `on` | findings file and chapter notes |
| `DOC_REVIEW_MODE` (new) | container | no | `on` | review mode is on unless this is `off`: a reviewer can open a review session (`?review=<language>`) on any host that is not on `DOC_REVIEW_DENY_HOSTS`; `off` turns it off on every host; see "Review mode" below |
| `DOC_REVIEW_DENY_HOSTS` (new) | container | no | `doc.bibleineverylanguage.org` | comma separated host names, without port, on which review mode is refused (matched exactly, any case); the api only. Blank is the default |
| `DOC_XREF_LINKS` (new) | container | no | `true` | working links inside Translation Notes |
| `DOC_MAX_SOURCE_FILE_MIB` (new) | container | no | `64` | the largest single file, in MiB, that is read from a source repository for a document; a larger file is not read and the document's findings name it |
| `DOC_PDF_ENGINE` (new) | container | no | compose `auto` (code `none`) | `auto`, `prince`, `weasyprint` or `none` |
| `DOC_BOOK_NAME_RULE` (new) | container | no | `written` | the only value of a product image |
| `DOC_SHELL_MODE` (new) | container | no | `fixed` | the only value of a product image |
| `DOC_PASSAGES_MODE` | container | no | `fixed` | the Passages app's flag set |
| `DOC_STET_MODE` | container | no | blank | the STET app's flag set (blank: the product's set) |
| `DOC_SOURCE_FIX_HINT` (new) | container | no | `neutral` | `neutral` or `none`; reaches the pages as `PUBLIC_SOURCE_FIX_HINT` |
| `RUST_LOG` | container | no | `info` | log level |
| `PUBLIC_DOC_VERSION` | image | no | the 8-character commit, baked into the image by the publish workflow | footer "system version". Not a deployment variable: compose cannot pass it without replacing or deleting the baked value (see below). A local build: `scripts/local-compose.sh build` bakes the commit (`-dirty` with tracked edits) instead of `rs-build` |
| `PUBLIC_DOC_BUILD_TIMESTAMP` | image | no | the build date (New York, MM-DD-YYYY), baked into the image | footer "released on"; same |
| `DOC_RS_TAG` (new; alias `IMAGE_TAG`) | compose | production: yes | `local` | image tag of every service (the old product's `IMAGE_TAG` still works when `DOC_RS_TAG` is not set); also the rollback |
| `API_HOST_PORT` | compose | no | `5005` | published API port (same name and default as the old product) |
| `FILESERVER_HOST_PORT` | compose | no | `8089` | published documents port (same) |
| `FRONTEND_HOST_PORT` | compose | no | `8001` | published UI port (same) |
| `WORKER_CONCURRENCY` | compose | no | `2` | jobs at once per worker process (DOC's worker) |
| `WORKER_APPS_CONCURRENCY` | compose | no | `2` | the same for the STET and Passages worker |
| `API_MEM` | compose | no | `768m` | memory limit of the api |
| `API_CPUS` | compose | no | `1.0` | CPU limit of the api |
| `WORKER_MEM` | compose | no | `8g` | memory limit of the worker (a PDF of the largest request peaks at 6.5 GB) |
| `WORKER_CPUS` | compose | no | `2.0` | CPU limit of the worker |
| `WORKER_APPS_MEM` | compose | no | `2g` | memory limit of the STET and Passages worker |
| `WORKER_APPS_CPUS` | compose | no | `1.0` | CPU limit of the STET and Passages worker |
| `VALKEY_MEM` | compose | no | `256m` | memory limit of the bundled Valkey |
| `FRONTEND_MEM` | compose | no | `384m` | memory limit of each frontend |

What changes for a devops flow written for the old product:

* **`DOC_L10N_APPROVAL` is `required` unless the demo overlay is used.** The compose file defaults to `required` (approved text only), as the code does. The demo opts in to machine-drafted words explicitly: `docker compose -f docker-compose.yml -f docker-compose.demo.yml up -d` (or `DOC_L10N_APPROVAL=draft` in `.env`); every document made that way says so. A production deployment uses the base file alone.
* **Image names, tag and ports.** The compose file and Docker Hub use the same names: `wycliffeassociates/doc-rs-core`, `wycliffeassociates/doc-rs-worker`, `wycliffeassociates/doc-rs-gateway`, `wycliffeassociates/doc-rs-frontend`, `wycliffeassociates/doc-rs-frontend-passages` and `wycliffeassociates/doc-rs-frontend-stet` (the `worker-apps` service runs the `worker` image). `docker compose pull` on a deploy host fetches exactly what `.github/workflows/docker-publish.yml` pushed, with no retagging, and a local `docker compose build` tags the same names. The repositories pushed to Docker Hub are named once, in the `env:` block `REPO_*` at the top of that workflow; `ci/check_image_names.py` (the static job) fails when the compose file's image names and those `REPO_*` names differ. **Devops must confirm these names.** They are not `wycliffeassociates/doc`, `doc-ui` and `doc-usfmparser` (there is no .NET parser, no Celery worker and no Flower any more). The tag variable is `DOC_RS_TAG`; `IMAGE_TAG` is read when `DOC_RS_TAG` is not set. The published ports and their names are unchanged (5005, 8089, 8001); the browser-facing API and documents are now served by the `gateway` service, and the UI at 8001 also serves the Passages and STET pages.
* **Obsolete names.** A leftover of the old product in the environment is ignored; the process logs **one** warning that lists those it found and starts normally: `CELERY_BROKER_URL` (the Rust platform does not use Celery; the queue store is set only with `DOC_JOBD_REDIS_URL`), `CELERY_RESULT_BACKEND`, `FLOWER_PORT`, `CELERY_DASHBOARD_HOST_PORT`, `PORT`, `HOST`, `BIND`, `WORKERS_PER_CORE`, `MAX_WORKERS`, `WEB_CONCURRENCY`, `LOG_LEVEL`, `ACCESS_LOG`, `ERROR_LOG`, `GRACEFUL_TIMEOUT`, `TIMEOUT`, `KEEP_ALIVE`, `API_LOCAL_PORT`, `API_TEST_BASE_URL`, `DOTNET_API_PORT`, `USE_GIT_CLI`, `DOWNLOAD_ASSETS`, `LOCK_TIMEOUT_SECONDS`, `CHECK_USFM`, `CHECK_ALL_BOOKS_FOR_LANGUAGE`, `USE_LOCALIZED_BOOK_NAME`, `SHOW_TN_BOOK_INTRO`, `LINK_RATHER_THAN_INCLUDE_TW_DEFINITIONS`, `LOGGING_CONFIG_FILE_PATH`, `WORKING_DIR`, `DOCUMENT_OUTPUT_DIR`, `STET_DIR`, `EN_RG_DIR`, `DOCX_TEMPLATE_PATH`, `TO_EMAIL_ADDRESS` (plus the twelve of the retired Python workers of the prototype). Through this compose file they do not even arrive: it passes only the names above.
* **Publishing.** `.github/workflows/docker-publish.yml` builds these six images, tags each with the full commit sha, the 8-character sha, the branch (or tag) slug and `latest`, pushes them with the secrets `DOCKER_HUB_USER` and `DOCKER_HUB_TOKEN`, and for `doc-dev.walink.org` calls the deploy hook (1Password item `DEPLOY-doc-dev-walink-org-token`, secret `OP_SERVICE_ACCOUNT_TOKEN`). It works as the Python platform's one workflow did: CI (`ci.yml`) runs on a push to any branch (not a tag) and on every pull request, and a push of any branch publishes once its CI run succeeded. Promotion to production is a merge into `doc.bibleineverylanguage.org`, which runs CI and publishes there like any other branch; devops relies on the branch tag and on `latest`. A push does not start the publish: the completion of the CI run of that push does (`workflow_run`, any branch), and its `gate` job lets it through only when that run concluded `success`, was started by a `push` (a pull request, the weekly schedule and a manual CI run that picked a few jobs do not count), came from this repository and the repository is `linearcombination/DOC`. The images are built and tagged from `workflow_run.head_sha`, the commit CI tested, not the branch tip at the time. The branch slug is lower case, with each run of characters other than a-z and 0-9 turned into one `-`, no leading or trailing `-`, at most 63 characters (`feature/Add.X` is `feature-add-x`, `doc-dev.walink.org` is `doc-dev-walink-org`). A push of a `v*` tag and a manual run of the default branch or a tag pass through the same gate, which asks the API for a successful push run of `ci.yml` with the same sha: a commit whose CI failed, was cancelled, is still running, was skipped by `[skip ci]` or is older than the run retention does not publish (the gate job turns red and says so); re-run CI for that commit (or push a new one), then start the publish again. A version tag has its own slug tag, and every publish (a branch push, a version tag, a manual run) moves `latest`, as in the Python platform. **There is no check that the commit is still the tip of its branch**, as in the Python platform: any commit that passed CI moves the branch tag and `latest` (and, for `doc-dev.walink.org`, calls the deploy hook), so re-running the CI run of an older commit restores that build (rollback by re-run). The cost is that a slower CI run of an older commit can move the tags back; the later publish wins. **One publish per branch at a time, and the one that started last wins**, as in the Python platform: a publish that starts cancels the publish of the same branch that is still running, with its image jobs and its deploy call, so the six images of the branch tag come from one run (six jobs push them, and two runs that overlap could otherwise leave the tag naming images of two commits). A publish of one branch does not cancel that of another, and a run that publishes nothing (the CI run of a pull request, a failed CI run, the weekly schedule) cancels nothing. A cancelled publish shows as cancelled in the Actions list, and its commit may lack some of its sha-named images; "Re-run all jobs" on it publishes that commit in full. "Started last" is about the run, not the commit: a rollback re-run is the newer run, so it cancels a publish of that branch in progress and finishes the older build, and it is itself cancelled if another publish of that branch starts before it ends (look at the Actions list before and after a rollback). `latest` is shared by all branches, so two branches publishing at the same time can still leave `latest` mixed until the next publish, as before; the branch tag and the sha tags are what to deploy from. A newer publish that cancels the older one and then fails part way leaves the tags part moved: that run is red. A pull request does not publish; a fork's push does not publish (the `workflow_run` path does not run there), and a tag or a manual run in a fork has no registry secrets and stops at the login. The registry and 1Password secrets are only in `docker-publish.yml`, not in `ci.yml` (`ci/check_workflow_pins.py` checks all of this, and runs the gate, tag and slug logic of the file, with a self-test). The repository's compose file names its images exactly as this workflow pushes them (`wycliffeassociates/doc-rs-core:<tag>` ...), so a host that pulls needs no retagging; `ci/check_image_names.py` keeps the two in step.
* **Branch protection.** Make the CI checks required on `doc-dev.walink.org` (and on `doc.bibleineverylanguage.org`): the checks are named `CI / <job name>`, for example `CI / CI result`, `CI / Static checks`, `CI / Rust tests (clippy, unit and integration against Valkey)` and `CI / Stack up, health checks, smoke test` (a pull request runs the same plain set as a push, see the comment at the top of `ci.yml`). `CI / CI result` fails unless the plan and those jobs all succeeded. Requiring the checks keeps a failing change out of the branch; the publish gate is the second line, for a push that reaches the branch anyway (an administrator's push, a check that was not required): it does not publish a commit whose CI did not succeed. The check names of the publish workflow (`Docker / ...`) are not required checks: it runs after the push.
* **Footer version.** The publish workflow bakes the short commit and the build date into the three frontend images (the build args `PUBLIC_DOC_VERSION_ARG` / `PUBLIC_DOC_BUILD_TIMESTAMP_ARG`, as the old workflow did) and checks them on the image before it pushes; nothing needs to be set at run time. Compose lists neither name for a frontend on purpose: `NAME: ${NAME:-x}` replaces the baked value with `x` (with nothing, by an empty string), and a bare `NAME:` makes Docker **delete** the variable when the host has none (CI found this: the smoke job's check of the footer variable failed on the first design). To override on one host, give the service the variable in a `docker-compose.override.yml`; a plain local `docker compose build` bakes `rs-build` and no date unless `PUBLIC_DOC_VERSION` / `PUBLIC_DOC_BUILD_TIMESTAMP` are set on the host when it builds. **For a local build that shows the real commit** run `scripts/local-compose.sh build` (or `up --build`; it takes the arguments of `docker compose`): it sets `PUBLIC_DOC_VERSION` to `git rev-parse --short=8 HEAD`, with `-dirty` added when a tracked file differs from that commit (untracked files do not count), and `PUBLIC_DOC_BUILD_TIMESTAMP` to today's date as the publish workflow writes it (MM-DD-YYYY, New York time). Values you set yourself are kept; without git it falls back to `rs-build` with one line on stderr. The same by hand: `PUBLIC_DOC_VERSION=$(git rev-parse --short=8 HEAD) docker compose build`. `ci/check_local_compose.sh` tests the script in the static checks job.

### The queue store's password

The queue store is not open to the other containers of the network: Valkey answers `NOAUTH` to a client that sends no password, and `protected-mode yes` and the bind of `containers/valkey.conf` are unchanged (the port is not published). Nobody has to set the password:

* **Generated.** The one-shot service `redis-secret-init` (`containers/redis-secret-init.sh`) runs before Valkey and the core services. When `redis_password` does not exist in the `redis-secret` volume it writes 48 hex characters from `/dev/urandom` to it (a temporary file, then a rename). It then writes the password in use to `redis_password_in_use` and `requirepass "..."` to the include file valkey-auth.conf (in the same volume), which `containers/valkey.conf` includes. Valkey, the API and both workers mount the volume read-only and wait for the step to complete (`service_completed_successfully`); the API and the workers read `DOC_REDIS_PASSWORD_FILE=/secrets/redis_password_in_use` (the settings reader prefers a `*_FILE` to the plain variable). The health check and the commands in this runbook read it as `REDISCLI_AUTH="$(cat /secrets/redis_password_in_use)"`.
* **Kept.** `docker compose down` and `up`, and any restart, leave the volume, so the password does not change. `docker compose down -v` removes the volume and `valkey-data` together: a new password and an empty store. If only one of the two volumes exists, the stack still starts: the password is applied from the include file at every start and is not stored in the append-only file, so a store that outlives its password is simply opened with the new one.
* **Replaced.** `DOC_REDIS_PASSWORD` (in `.env` or the environment), or `DOC_REDIS_PASSWORD_FILE` (a file on the host), is used instead of the generated one; the first wins when both are set. The generated file is left where it is, so removing the setting returns to it.
* **Rotating it.** Either set (or change) `DOC_REDIS_PASSWORD`, or make a new generated one: `docker compose down && docker volume rm doc-rs_redis-secret`. Then `docker compose up -d`. Queued jobs and finished documents are kept (they are in `valkey-data` and `output`). A restart of single services is not enough: the step runs once per `up`, so run `docker compose up -d --force-recreate` or `down` and `up`.
* **Where it can be read.** In the volume (files readable by every container that mounts it, which are this stack's: keep other containers from mounting `doc-rs_redis-secret`; on the host only root reads the volume); with an explicit `DOC_REDIS_PASSWORD`, also in `.env` or the environment of the host and in `docker inspect` of `redis-secret-init`. It is not in a log, in the process list of any container, nor in the environment of the API, the workers or Valkey.

### Review mode (a reviewer reads the machine-drafted words)

Review mode lets a reviewer read the machine-drafted words of DOC, Passages and STET where they appear (`https://<host>/?review=fr`), answer each word, and download an answers sheet (`fr.csv`) that `ci/approve_labels.py` reads. Nothing is stored on the server. It is **on by default on every host except the production host** (`doc.bibleineverylanguage.org`), so a reviewer who opens a link on a running site needs no setting changed by anyone. Two settings of the api control it; both are in `docker-compose.yml` and in the table above.

* **`DOC_REVIEW_MODE`** is on unless it is `off` (any case). `off`: the api has no review route on any host, a review address changes nothing in a page, and every other answer is the same as without the feature.
* **`DOC_REVIEW_DENY_HOSTS`** is a comma separated list of host names without port, matched exactly and in any case; the default is `doc.bibleineverylanguage.org` (it serves STET and Passages as paths on the same host). A request whose host is on the list, or whose host cannot be read, gets `404` with an empty body, the answer of a route that does not exist. Every other host is answered. A name that only looks like a listed one (`doc.bibleineverylanguage.org.example.net`, `not-doc.bibleineverylanguage.org`) is not refused. A final dot is the same host (`doc.bibleineverylanguage.org.` is refused).
* The host is read from the `Origin` header of the call (a browser sends it when the page calls the api), else from `Host`; when both are there and either one is on the list, the request is refused. `X-Forwarded-Host` is not read, because a client can send it. This is a **product control, not a secret**: a program outside a browser can send any header, and the machine drafts are in the public repository in any case.
* **Approval stays required on a shared host.** Review mode leaves `DOC_L10N_APPROVAL` alone: an ordinary visitor of the same site sees approved words only, and only a review session (that tab) reads the drafts of one language. A stack whose `.env` sets `DOC_L10N_APPROVAL=draft` shows drafts everywhere, review or not. **Keep `DOC_L10N_APPROVAL=required` on any shared host** (it is the default of `docker-compose.yml`; the demo overlay `docker-compose.demo.yml` is the one thing that sets `draft`).
* **Use it:** nothing to set. On a pre-production site send the reviewer `https://doc-dev.walink.org/?review=<language>`; on your own machine run `docker compose up -d` and open `http://localhost:8001/?review=fr`.
* **Turn it off:** put `DOC_REVIEW_MODE=off` in the host's `.env` (or its environment) and recreate the api (`docker compose up -d api`). It is off on every host then, whatever the deny list says.
* **Add a second production name:** put both names in `DOC_REVIEW_DENY_HOSTS` (`DOC_REVIEW_DENY_HOSTS=doc.bibleineverylanguage.org,doc.example.org`; the list replaces the default, so keep the first name), recreate the api, and add the name to the two `map` blocks at the top of `containers/gateway/default.conf`.
* **Two layers keep it off the production host.** The api refuses the deny-listed names by itself, from the `Origin` and the `Host` it receives (a call from the production page that carries its public `Origin` is refused even if a front proxy has rewritten `Host`; a call with no `Origin`, such as a plain same-site GET, is judged by `Host` alone). The gateway (`containers/gateway/default.conf`, the same file on every host) answers `404` to an address with a `review` argument and to `/l10n/review/...` when the request is for `doc.bibleineverylanguage.org` (its `Host`, or the `Origin` of a call from that site's page), whatever the settings say. The gateway forwards `Host` as received and sets no `X-Forwarded-Host`; the api reads `Origin` and `Host` only. The check `ci/check_gateway_review_refuse.sh` runs the gateway image and proves the gateway layer; the api tests (`crates/doc-l10n-svc/tests/review.rs`) prove the api layer with no gateway. A front proxy has to pass the public name on in `Host`.
* **Analytics:** a review session does not load Google Analytics, on DOC, Passages or STET.
* **Answers, starting over, and the file.** A reviewer's answers are kept in the browser's local storage (key `doc.review.answers.v2.<lang>`), for the address opened and shared by the three apps on it, and they stay after a reload and a closed tab; nothing is stored on the server. Two tabs on one language share them and do not undo each other, and Clear my answers in one tab empties the others. An answer belongs to the text the reviewer saw: after a deploy that changes the English or the draft of a word, the answer of that word is not counted and not written to the file, and its card says that the text changed (a wording the reviewer wrote stays in the box of the card). A reviewer who tests twice or shares a computer clears them with the **Clear my answers** button in the review bar (it asks first and removes only that language's answers; downloaded files are not changed), or by clearing the site data of the address in the browser. The file the reviewer downloads has the place of each word (the text the screen shows under "Where it appears") in its `notes for reviewer` column, after the note about curly brackets when there is one, and for the punctuation-only and language-name entries what the entry is; a row with an answer also says there which text it was answered for (two hashes), and `ci/approve_labels.py` refuses a row whose hashes are not the catalog's now. Details: `docs/REVIEW-MODE.md`.

### Every setting of the services

These are the settings of the `doc-jobd` binary. The compose file passes a container only the names in the devops table above; to set another one, list it under `environment:` in a `docker-compose.override.yml`.

| Variable | Default | Meaning |
|---|---|---|
| `DATA_API_URL` | required | The BIEL GraphQL endpoint. |
| `DOC_JOBD_ROLE` | `all` | `all`, `api`, `worker`. |
| `DOC_JOBD_STORE` | `redis` | `redis` (Valkey too) or `memory` (one process, nothing survives a restart; tests and local development). |
| `DOC_JOBD_REDIS_URL` | `redis://127.0.0.1:6379/0` | `rediss://` for TLS. |
| `DOC_REDIS_PASSWORD` / `DOC_REDIS_PASSWORD_FILE`, `DOC_REDIS_USERNAME` | none | Credentials kept out of the URL (the URL is redacted in logs). |
| `DOC_REDIS_CA_FILE` | system roots | PEM root to trust for a private CA (needs `rediss://`). |
| `DOC_JOBD_NAMESPACE` | `docjobs` | Key prefix; several services can share one Redis. |
| `DOC_JOBD_WORKER_ID` | `w<pid>-<start token>` | Identity of this process in the queue and in the metrics. **Must be unique per start**: a restarted process that reuses its predecessor's id is treated as that predecessor: the same owner name on its claims, the same row in the metrics (found in the container operations run; in a container the pid alone repeats on every restart, hence the token). Set it only if you can guarantee that. The reaper takes back a job claimed under the process's own id when the process is not running it (a claim whose reply was lost, a predecessor's job), once its lease has lapsed; a job the process is running is left to its own heartbeat. |
| `DOC_SHELL_ADDR` | `127.0.0.1:8081` | Listen address of the API. |
| `DOC_SHELL_MODE` | `fixed` | `fixed`, the only value of a product image (a product image refuses any other value). |
| `DOC_JOBD_OUTPUT_DIR` | `document_output_rs` | Where documents (`<key>.docx`, `<key>.html`, `<key>.findings.json`) are placed. Scratch is `.scratch/` inside it. |
| `ASSET_CACHING_PERIOD` | `30` (minutes) | DOC's window: a document younger than this is served again, a repository copy younger than this is reused. |
| `ASSET_CACHING_ENABLED` | `true` | DOC's old switch. `false` is the same as `ASSET_CACHING_PERIOD=0`: no document and no repository copy is reused, every request is made again. `true`, blank or unset keeps the period. Any other value is a start-up error. |
| `DOC_JOBD_OUTPUT_GRACE_MS` | 1800000 | Outputs older than the window plus this are deleted by the janitor (`DOC_JOBD_JANITOR_EVERY_MS`, 300000). |
| `DOC_JOBD_CONCURRENCY` | `2` | Jobs at once per worker process. |
| `DOC_JOBD_LEASE_TTL_MS` | `60000` | Time a dead worker's job stays invisible before another worker takes it (recovery latency; also the longest tolerated stall of the heartbeat). Must exceed `DOC_JOBD_REAP_EVERY_MS` (5000). |
| `DOC_JOBD_MAX_ATTEMPTS` | `8` | Attempts per job; backoff is jittered between `DOC_JOBD_BACKOFF_BASE_MS` (5000) and `DOC_JOBD_BACKOFF_CAP_MS` (300000). |
| `DOC_JOBD_JOB_CEILING_MS` | `1800000` | One attempt's ceiling over all stages. |
| `DOC_JOBD_STAGE_{LOCATE,PROVISION,PARSE,ASSEMBLE}_MS` | 300000 / 900000 / 300000 / 300000 | Per-stage deadlines (generous: a request should end with a document). |
| `DOC_JOBD_DRAIN_DEADLINE_MS` | `120000` | On SIGTERM: how long running jobs may finish before they are handed back to the queue. |
| `DOC_PDF_ENGINE` | `none` (compose: `auto`) | `none`, `prince`, `weasyprint` or `auto` (the request's `use_prince` picks: Prince, else WeasyPrint). Set it on **both** the API (it answers 501 for `generate_pdf` when it is `none`) and the worker. The worker writes the PDF's HTML (`doc-look`) and runs the engine itself (own process group, deadline `DOC_PDF_DEADLINE_MS`, cancel, output validated; Prince asked for and missing or failing: `weasyprint` makes the PDF and the findings file carries `pdf_engine_fallback` with the reason). There is no Python path and no remote service. |
| `DOC_SOURCE_FIX_HINT` | `neutral` | `neutral` or `none`. Whether the findings panel of DOC's result page (and, since the findings work, of the STET and Passages pages: the same component) adds the pointer sentence ("Source text problems like this are normally corrected in the source resource itself, by the team that maintains it. The details below say where to look.") under defects of the source text. It is a setting of the **front-end** services (`frontend`, `frontend-passages`, `frontend-stet`): compose passes it as `PUBLIC_SOURCE_FIX_HINT`, which the page reads at run time (no rebuild). The sentence "This comes from the source resource, not from DOC. DOC printed the text as the resource has it." is always shown with such findings. |
| (the docx) | always the Rust writer | The docx is made in-process by `doc-docx` in the worker. There is no engine variable, no Python process, no Python service. |
| `DOC_FINDINGS` | `on` (compose: `on`) | The findings setting (decision of 2026-12-08), read once at start by the API and every worker (**they must agree**: it is part of the cache key). `on` / `true` / `1` / `yes`: the findings about each document's source text are collected, `<key>.findings.json` is written (DOC, Passages and STET), the result page shows it, and a DOC Bible document carries the notes described under "Findings" below. `off` / `false` / `0` / `no`: no findings file, no note, nothing about the source text is collected, and the documents are byte for byte what they were before the setting existed. Any other value is a start-up error (exit 2). Not a per-request or per-page switch. |
| `DOC_GENERATED_LINE_SMALL` | `on` | The footer of DOC documents (decision of 2026-12-12 and 2026-12-13), read once at start by the API and every worker (**they must agree**: part of the cache key of a document with a non-English footer, `_g8v2`). `on`: the "Generated on" line at 8 pt and "Page n of N" at 10 pt in the Word file and the PDF (the PDF's two side boxes 2.2 in, the centre box 1.87 in), and the line starts on the third page (the front pages, the docx's first section, have the logo only) in both. `off` / `false` / `0` / `no`: the earlier layout, the 10 pt line and 12 pt page text, the line on every PDF page, byte for byte as before. See "The footer's line and page text: smaller" below. |
| `DOC_JOBD_DUMP_PARTS` | unset | **CI only.** Set (to `1`) and the worker keeps, beside the served documents, for every docx job `<key>.docx-job.json` = `{"book_name","title1","title2","year","parts"}` (exactly the writer's inputs), and for every PDF job `<key>.parts.json`, `<key>.look-parts.json` (with `year`) and `<key>.look.html`. `ci/docx_compare.py` reads the first. Never set in production (extra disk, and the files are served). |
| `DOC_JOBD_FIXED_CLOCK_UNIX` | unset | **Test hook; never set it in production.** Seconds since the epoch: the generated documents' "generated on" time (the footer line of DOC, STET and Passages documents, UTC) and copyright year read this instead of the system clock. |
| `DOC_PRINCE_BIN` / `DOC_WEASYPRINT_BIN` | `prince` / `weasyprint` | The commands the worker runs for the PDF. `weasyprint` is a pip package in a venv in the worker image (the only Python in any production image; not DOC code). |
| `DOC_PDF_LOOK` | `docx` | `docx`: a PDF request runs the core a second time in the structure the docx reads (`proposed_look`) and the PDF is made in the docx's look from those parts (`crates/doc-look`; `python/pdf_look.py` is its CI oracle: the docx's style table as CSS, its front matter, running header and footer); the request's HTML (DOC's own markup, which DOC's tests parse) is unchanged. `doc`: the PDF is DOC's own HTML through the engine, as before. |
| `DOC_XREF_LINKS` | `true` | Links inside Translation Notes (a reference to another note, a Translation Words link in a note introduction) in the printed documents. `true`: a link whose target is in the same document is a working internal link (Word: hyperlink to a bookmark; HTML/PDF: `<a href="#id">`), with **no** underline and **no** colour in Word and in the PDF; a link whose target is not in the document is plain text and one finding `xref_dead_in_output` per document, language and resource type says how many and gives up to three examples. `false`: no note link at all, every one is plain text and no finding (external `https://` links are not touched). Cached documents keep the setting they were made with until they expire. |
| `DOC_MAX_SOURCE_FILE_MIB` | `64` | The largest single source file, in MiB (a whole number, at least 1), that DOC, STET and Passages read from a repository; read once at start by the API and every worker (give them the same value). The size of a file is asked of the file system before any of it is read. A file above the limit is not read: the document is made without it (a book whose file is too large is treated as a book the repository does not have), and the findings of the document get one `source_file_too_large` record per file, in the group "About the source resources", that names the repository, the file, its size and the limit. What to do with one: the people who keep the repository can split the file; if the file is right as it is, raise this value and restart (a document already made is served from the cache until it ages out). The largest file of the 34 repositories the tests pin is under 4 MiB, so the default leaves room sixteen times over; the limit is there because a repository is other people's data and one file of any size would otherwise be read whole into the memory of a worker. |
| `DOC_BOOK_NAME_RULE` | `written` | `written` keeps the book names exactly as the source writes them, in the book list and in every document (DOC's normalisation, which turned the all-capitals `IMAMAT` into `1 Mamat`, is not applied; nothing is upper- or lower-cased; the one choice made is between two spellings the source gives: when a source's `\h` is entirely upper case and its `\toc1` or `\toc2` is the same word ignoring case but not entirely upper case, that `\toc` spelling is the name (an info finding says so)); `doc` (DOC's normalisation) exists only in the CI comparison image and is refused by a product image. DOC's own UI test for Amharic now expects the name as written. |
| `DOC_CORE_MODE` | `child` | `child` (killable process, `DOC_JOBD_CORE_DEADLINE_MS`) or `inline` (blocking pool; not cancellable). |
| `DOC_JOBD_MAX_BODY_BYTES` | `262144` | Larger request bodies get 413. |
| `DOC_JOBD_MAX_RESOURCES` | `800` (the product decision; the wizard's largest request from the real catalogue is 660, its theoretical largest, two languages x 66 books x the six types it offers, 792) | Most resource requests per document request (a resource is one language, one book and one resource type); a request above it is refused with a typed 422 whose message names the limit and the count. Language codes are 1 to 35 letters, digits, hyphens (422 otherwise). |
| `DOC_JOBD_MIN_FREE_MB` | `512` | Below this much free space on the output filesystem new requests get a typed 503 `disk_space_low` and running jobs fail transiently (retried). |
| `DOC_SHELL_CLONE_LOCK_WAIT_SECS` | 660 | How long a process waits for another process's clone of the same repository (see "The repository cache and the clone lock"); after that it clones itself. `DOC_JOBD_CLONE_LOCK=false` turns the lock off (a test control). |
| `SEND_EMAIL`, `SMTP_HOST`, `SMTP_PORT`, `SMTP_TLS` (`none`/`starttls`/`tls`), `SMTP_USER`, `SMTP_PASSWORD[_FILE]`, `FROM_EMAIL_ADDRESS`, `EMAIL_SEND_SUBJECT`, `SMTP_CA_FILE` | disabled | The email step. The login name is `SMTP_USER`; when a password is set and `SMTP_USER` is not, it is `FROM_EMAIL_ADDRESS`, which is what DOC's Python does (`email_utils.py`: `login(sender, password)`), so the old three names (`SEND_EMAIL`, `FROM_EMAIL_ADDRESS`, `SMTP_PASSWORD`) are enough. `SMTP_USER` without a password is refused at start. Credentials with `SMTP_TLS=none` are refused at start. |
| `DOC_TEMPLATES_DIR` | `../../../data/templates/html` relative to the binary | DOC's own template files for the HTML header (checked at start). |
| `DOC_JOBD_OPS_ADDR` | none | A `worker`-only process serves `/health/status` and `/metrics` here. |
| `DOC_JOBD_BEAT_EVERY_MS` | `5000` | Each process reports itself to Redis; three missed beats = down. |
| `RUST_LOG`, `DOC_SHELL_LOG_FORMAT=json` | `info`, text | Log level and format. |

### The footer's line and page text: sizes and front pages (decisions of 2026-12-12 and 2026-12-13)

In a language with a long sentence (Cebuano: "Gihimo kaniadtong 2026-12-12 19:30:39", "Panid 198 sa 198") the line at 10 pt wrapped in the PDF and reached back to "Page n of N" in Word. A DOC document now writes the **"Generated on" line at 8 pt** (`doc_look::css::GENERATED_SMALL_PT`: provenance) and **"Page n of N" at 10 pt** (`doc_look::css::PAGE_SMALL_PT`: navigation, larger than the line), in the Word file (`w:sz` 16 on the line, 20 on the words and the two counters) and in the PDF (`@bottom-center` 10 pt, the end box 8 pt; the side boxes 2.2 in instead of 2.45, so the centre box is 1.87 in and "Ukurasa wa 198 kati ya 198", the longest in the catalog, is 1.77 in at 10 pt and stays on one line; the line is 2.08 in in Cebuano). The line **starts on the third page** in both formats: the Word file's first section (the title page and the licence page) has the logo only, and in the PDF `@page front` now also empties the line's box (`@bottom-right`, `@bottom-left` right to left), not the logo's. The running header, the body and the logo are unchanged. STET and Passages are not touched (their line is 10 pt and their page number is a bare number).

* **Flag:** `DOC_GENERATED_LINE_SMALL` (default `on`) carries all of it (sizes and front pages; no second flag: the two changes are one footer layout the product owner asked for together); `off` is the earlier layout: 10 pt line, the style's 12 pt page text, 2.45 in boxes, the line on every PDF page, byte for byte what was written before. DOC has no flag set of its own (the Passages and STET apps have theirs), so this is one boolean of the job daemon's configuration like `DOC_FINDINGS` (`PipelineConfig::generated_small`), carried to the writer as `Job::generated_half_points` (the line's size; the page text's follows) and to the PDF as `pdf_document_sized`.
* **Cache:** a document whose footer is not English gets the key suffix `_g8v2` (`pipeline::generated_suffix`, `GENERATED_LAYOUT`; the first small layout was `_g8`), so a non-English document cached before this change is made again; the English key stays DOC's own (the e2e suites compare keys with the Python stack's), and an English document cached before the change is served for at most `ASSET_CACHING_PERIOD` (30 minutes).
* **Comparison:** the dumped jobs (`<key>.docx-job.json`, `<key>.look-parts.json`) carry `generated_pt` (the line's size, 8; the page text's 10 pt and the front pages follow from it); the Python twin (`gen_docx.build(..., generated_pt)`, `base_docx.build_base`, `pdf_look.page_css(..., generated_pt)`) writes the same bytes, so the byte comparisons stay green without an allowance. Golden: `crates/doc-docx/tests/golden/generated-footer-small.docx`.
* **Hand check:** `cargo run -p doc-jobs --example footer_samples -- OUT_DIR LANG NAME before|after [FACTOR]` (a document of more than 100 pages in a label language, under the approval switch `draft`), then Prince and LibreOffice.

### The footer's "Generated on" line: DOC, STET and Passages (decision of 2026-12-08)

Every DOC Bible document (every strategy, every resource combination, every language) has the line in the footer of its pages, in the Word file and in the PDF, as STET and Passages have.

* **Word.** The page footer paragraph (`Footer` style) is **a tab, "Page n of N", a tab, "Generated on ..." at 10 pt**: the same shape as the STET and Passages footer (tab, `PAGE`, tab, line). The style's stops (centre at half the
  text width, right at all of it) are the only ones, so "Page n of N" stays on the centre line, where the page layout the product owner gave has it, and the line ends at the right margin. The logo stays anchored at the left. The paragraph is no
  longer `jc=center` (a centred line would shift the tab stops). The title page's footer (the logo alone) has no line, as in that layout, which has no date anywhere and no copyright or licence in the footer (they are on the title page).
  In a right-to-left document (an Arabic, Persian or Urdu label set) the paragraph is `w:bidi`, so Word reads the stops from the right: the logo is at the right, the line at the left, as for STET.
* **PDF.** The margin box at the end edge of the page foot, `@bottom-right` (`@bottom-left` in a right-to-left document, where the logo has the right): the same text at 10 pt, aligned to that edge; the two side boxes are 2.45 in so the
  page-number box stays centred. A line longer than 2.45 in (the English one is 2.26 in; Malagasy 2.77 in) wraps inside its box in the PDF and in Word is pushed against the page number; none of the 37 drafts is longer than 23 characters of words.
* **Words.** The catalog message `doc_generated_on` ("Generated on {timestamp}"), in the first requested language's label set like the footer's "Page n of N" and the title page: machine drafts in 37 languages (DOC's own words, read only under
  `DOC_L10N_APPROVAL=draft`; `required` and an unapproved language print the English sentence and the English format). The sentences are the ones Passages already has (`passages_generated_on`), and STET's `stet_footer` is the same sentence without the time.
* **The time.** The generation time in **UTC** (the one clock the job daemon reads: the system clock, or `DOC_JOBD_FIXED_CLOCK_UNIX` in tests), **Western digits in every language** (decision G2), 24 hour, in **ISO form `YYYY-MM-DD HH:MM:SS`** (`2026-12-08 15:04:09`) in **every language** (decision of 2026-12-08). One function prints it for all three apps, `doc_l10n::iso_timestamp` (`crates/doc-l10n/src/generated.rs`): DOC's `Labeler::generated_on`, STET's footer (`doc-stet/src/job.rs`) and Passages' footer (`doc-passages/src/job.rs`) call it, so a DOC, a STET and a Passages document write the time alike. There is no per-language date format and no 12-hour format. STET used to print the language's approved `stet_date_format` (English `11/26/2026`, twelve languages day first); that catalog message is gone (nothing reads it), and DOC's Python STET (`backend/stet/domain/strings.py`) still has its own table, kept in `doc-stet/src/strings_gen.rs` only as the record the drift check compares.
* **A cached document keeps its time.** The line is written when the document is made; a request served from the cache (`cache hit: a fresh document exists`) returns the file as it was, so a document shows the time it was **generated**, which can be
  up to `ASSET_CACHING_PERIOD` (30 minutes by default, the cache window) older than the request. STET and Passages behave the same. The Word file and the PDF of one request are made by two jobs, so their times may differ by seconds or more. Tested by
  `doc-jobd/tests/p7.rs::a_cached_docx_keeps_the_time_it_was_generated_at`.
* **The job key does not change.** The time is not in the key (it could not be: the same request would have a new key each second). An **English** document cached before this version has the line missing until its cache entry expires or is removed
  (`DOC_JOBD_OUTPUT_DIR`), exactly as for the chapter notes; a document in a language whose label words are read has a new `_l<8 hex>` (the label group has a new message, so its catalog version changed) and is rebuilt once.
* **Not changed:** DOC's HTML view (it has the header's old "generated" time from DOC's template, and no footer), footnotes, findings, book names, TW-only and TN-only documents.
* **The Python twin** (`python/docx/gen_docx.py` `build(..., generated_on)`, `base_docx.build_base`, `python/pdf_look.py`) takes the same text and writes the same bytes; the byte comparison (`ci/docx_compare.py`, the docx goldens
  `generated-footer*.docx`, the look goldens `css-page-generated.css`, `html-pdf-1c-generated.html`) stays green. The worker's dump (`DOC_JOBD_DUMP_PARTS`) now carries `generated_on` in `<key>.docx-job.json` and `<key>.look-parts.json`.

### Findings: the setting, the file and the notes in the document (decision of 2026-12-08)

`DOC_FINDINGS` (`on` by default) is the one setting behind three things: the findings file `<key>.findings.json`, the findings panel of the result page (which only reads that file) and the short notes in the document itself. With it **off** there is no file (the page shows nothing), no note, and the document is exactly the one made before the setting existed. DOC does not repair the source text (that is the source team's work, in the source resource); it prints the text as the resource has it, and says so where a reader can see the problem.

* **The notes are for DOC's Bible documents only** (the USFM books of a DOC document, in every layout: by book, by chapter, and the verse layouts). Passages and STET documents carry no note (their cells are single passages, not chapters); their findings file follows the setting.
* **Which chapters.** A chapter gets one note when the source findings of its book touch it in one of four ways (the four effects a reader sees): verses run together (`verse-number-glued`); no verse numbers (`chapter-without-verse-markers`, `verse-number-bare`); verses missing, repeated or out of order (`verse-duplicate`, `verse-out-of-order`, `verse-without-designator`, `chapter-duplicate`, `chapter-out-of-order`, `chapter-gap`); a note that was not closed (`unclosed-note`: footnotes print in Bible documents, and the parser ends a note at the next verse or chapter marker, so the text of that verse after the missing `\f*` is printed in the note, not in the verse). Every other finding (stray or unknown markers, HTML in the text, merge-conflict lines, a malformed number) stays in the file and gets no note. A chapter touched by several findings gets **one** note, with one sentence per effect in the order above.
* **The words** are DOC's own and neutral (they name no tool and do not say "error"): "This comes from the source resource, not from DOC. DOC printed the text as the resource has it." and then, per effect, "Some verse numbers in this book are not written in the form the text format requires, so some verses are printed run together." / "The verse numbers of this chapter are not marked in the source text, so it is printed without them." / "Some verses of this chapter are missing, repeated or out of order in the source text." / "A note in this chapter is not closed in the source text, so the text after it is printed in the note, not in the verse." They are label messages `common_source_note_*` (docs/L10N.md), in the label language of the document's first language, a machine draft only under `DOC_L10N_APPROVAL=draft` (English otherwise).
* **Where it is.** At the start of the chapter, in a paragraph of its own (the same quiet look as the notice for a language with no verse text: 9 pt, grey, italic; upright and bidi in an Arabic, Persian or Urdu label set), between the section's heading and the chapter's number. In the verse layouts it is before the first verse of the chapter. The Word document, the PDF (in the docx's look) and DOC's own HTML carry the same note.
* **Cache key.** With the setting on (the default) and the notes in English (every English label set, and every language whose notes are the English ones because no draft is read under `DOC_L10N_APPROVAL=required`), the key is the bare `request_key` (plus the `_l...` of the label sets). With the notes in another language's machine draft the key has `_n<8 hex>` after that: the hash of the words (language, sentences, draft or not), so an approved or reworded sentence is another key. Off, the key has `_nf` after it. Flipping the setting never serves a document made the other way: the keys differ. **Deploying this version:** a document cached before it (made without notes; for a chapter with an unclosed note, before the fourth sentence) has the on key of an English document, so a defective Bible cached earlier keeps its old text until the document cache (`DOC_JOBD_OUTPUT_DIR`) is emptied or the file removed; nothing else needs flushing.
* **The pointer to where a source problem is corrected** is the panel's setting `DOC_SOURCE_FIX_HINT` (another task); it is never in a document.

### Findings on the STET and Passages pages (decision of 2026-12-11)

The STET and Passages result pages show the same findings note as DOC's, under the download link (the kit's `DocumentFindings`; `docs/L10N.md`, "Findings for STET and Passages"). Operations:

* **The route.** `GET /stet/findings/{key}` (doc-stet-svc) and `GET /passages/findings/{key}` (doc-passages-svc), `key` being the document key the generation answered with. Each reads `<DOC_JOBD_OUTPUT_DIR>/<key>.findings.json` and answers it summarised: one entry per code, severity and language (and book, resource, repository), with `count` and up to ten `examples`. `404` with `{"detail", "code": "findings_not_found"}` when there is no file; the page shows nothing then, by design (no note, no error). The answer is `Cache-Control: no-store`. A key with anything but letters, digits, `_`, `-` and `.` is a 404 (no path is ever built from it). The gateway needs no new location: on `:5005` everything that `containers/gateway/default.conf` does not name goes to the API, which serves both routes (the file server's location for `<key>.findings.json` is DOC's and is not used by these two pages).
* **The switch.** `DOC_FINDINGS=off` writes no file, so both routes answer 404 and the pages show no note. The Python stack has no such route: its pages are the original ones.
* **Check by hand.** `curl -s $API/stet/findings/<key> | jq` (or `/passages/findings/<key>`); the raw file is next to the document: `curl $FILES/<key>.findings.json`. If the summary shows fewer entries than the file has records that is the grouping, not a loss: `count` says how many.
* **A page shows no note though the file has entries:** every code in the file is either shown or hidden on purpose (`HIDDEN_CODES` in `frontend-kit/src/findings.ts`; `compat_flags` is in every STET and Passages file and is never shown); a page that shows only hidden codes shows nothing. Information-only files show the quiet "Details about this document" link, not "N notes".

## 3. Redis (or Valkey) persistence and security

* **Persistence.** Run with `appendonly yes` and `appendfsync everysec` (what the tests and the demo use): a restart or
  a crash loses at most the last second of state; queued jobs and running jobs survive. Snapshots (`save`) are not
  needed. DOC's own compose file sets no persistence today. Without persistence a Redis restart loses every queued job
  and every job's state (section 8); documents already on disk stay valid.
* **Memory.** The state is small (a job hash of a few KB, expiring after 24 h; the histogram counters). `maxmemory-policy noeviction`.
* **Auth and TLS.** `requirepass` (or ACL users) plus `DOC_REDIS_PASSWORD` (the compose stack generates one: "The queue store's password" in section 2); TLS with `tls-port`, `tls-cert-file`,
  `tls-key-file`, `tls-ca-cert-file` and `rediss://...` with `DOC_REDIS_CA_FILE` for a private CA. All of it is covered by
  `redis_password_and_tls_are_supported`. Servers must be built with `BUILD_TLS=yes` (`scripts/build-servers.sh` does).
* **Redis and Valkey** both pass the whole suite (section 9 of `COMPARISON.md`).

## 4. Starting, stopping, draining

* **Start:** `doc-jobd` with the environment above. It waits for Redis if Redis is not up yet (it does not exit). On start a
  worker removes scratch directories older than two job ceilings (dead attempts) and logs how many.
* **Stop / drain:** `kill -TERM <pid>`. The process stops claiming jobs, lets running jobs finish for up to
  `DOC_JOBD_DRAIN_DEADLINE_MS` (log line `draining`), then cancels what is left: the PDF engine and the core child are
  killed and the job is **handed back to the queue without counting an attempt** (`drain deadline: handing the job back
  to the queue`); another worker, or this one after a restart, finishes it. The process exits 0. Set the platform's stop
  grace period above the drain deadline plus about 30 s. SIGKILL is also safe, at the price of the lease wait (section 6).
* **Rolling restart:** stop one process at a time; the others keep claiming.

## 5. Logs: what each line means

JSON lines with `DOC_SHELL_LOG_FORMAT=json` (fields at the top level). **Every job line carries `request_id`** (the HTTP
request's `X-Request-Id`, or one made by the API; echoed in the response header), 
Follow one request: `grep '"request_id":"<id>"' log`.

| Message | Meaning |
|---|---|
| `request` | One HTTP request (method, path, status, ms). Health and metrics scrapes are not logged. |
| `document request accepted` | A job exists: `task_id`, `key`, `kind` (docx/html), `coalesced=true` if it joined a running identical request. |
| `attempt started` | A worker claimed the job (`attempt` n of `max`). One line per attempt. |
| `stage finished` / `stage failed` | One line per stage per attempt: `stage` (locate, provision, core, docx), `ms`, `ok`, `error`. |
| `cache hit: a fresh document exists` | The output was younger than the window; nothing was rebuilt. |
| `docx written by the core` | The docx was made by the Rust writer in the worker process (wall time). |
| `pdf engine finished` | The PDF engine (`engine` prince or weasyprint) ran to the end; `pdf_engine_fallback` in the findings says Prince was replaced. |
| `document placed` | The file is in the output directory (atomic rename); `total_ms`. |
| `docx worker warnings` | The Word writer noticed something (a warn line, the document is made): `warnings` is the count and `first` the first five, each with what it is about. A link to an id the document does not have is plain text (`internal link to #x has no target in the document; left as text`). A tag read with a quote or a bracket that never closes (`<h2> has an attribute value with a new line: a quote was probably never closed ...`, `<a> is never closed before the end of the part ...`) means the writer, reading as Python's tolerant HTML parser does, took the text up to the next quote for that tag's attributes and the content in between is missing from the Word file: look at the id or attribute named in the excerpt in the document's source (a Translation Words file name with a space once did this to es-419). A warning only: the bytes are what they were. CI (`docx`, `tw-link-class`) fails on such a line. |
| `attempt succeeded; job done` | Terminal success. |
| `attempt failed (transient); will retry` | `code`, `error`, `retry_in_ms`: the job is parked and comes back. The UI never sees FAILURE for this. |
| `attempt failed; job failed` | Terminal failure: `code`, `retryable`, `exhausted` (attempts used up). The status answer is `FAILURE` with `{code, message, retryable}`. |
| `lease lost: another worker owns this job now` | This worker was stalled past the lease; it stops and writes nothing (fencing). |
| `stalled jobs (worker lost) queued again` | The reaper found jobs whose worker died, or a job this worker claimed and is not running (the reply to its claim did not arrive); counted in `doc_stalled_recoveries_total`. |
| `core stage killed (process group)` | A hung or runaway core child was killed at its deadline; the attempt is retried. |
| `repository fetched` / `clone attempt failed, will retry` / `clone failed, giving up` | One line per clone attempt. |
| `waiting for another process's clone of this repository` / `clone lock acquired after waiting` | Another process is cloning the same repository; this one waits, then reuses the finished copy. Repeated every 30 s while waiting. |
| `clone lock file unavailable; cloning without it` / `clone lock unavailable on this file system; cloning without it` / `another process held the clone lock for the whole wait; cloning anyway` | The cache directory cannot hold a lock file, or the wait ran out; the clone proceeds (a duplicate clone is only wasted work). |
| `removing what an earlier clone left behind` | A process died mid-clone; the next one removed its unfinished `tmp-*` directory. |
| `catalog refreshed` / `catalog attempt failed, will retry` / `serving the stale catalog` | Data API health. |
| `email sent` / `email not sent` / `the email may or may not have been delivered...` | The email step (section 7). |
| `janitor removed files` | Expired outputs or dead scratch removed. |
| `store unavailable while claiming; will retry`, `cannot reach Redis; retrying` | Redis is down; the process waits with backoff and recovers by itself. |

Error codes in `attempt failed` and in the FAILURE result: transient (retried): `catalog_unavailable`, `repo_unavailable`,
`docx_render_failed` (a panic in the writer), `docx_output_invalid`, `core_timeout`, `core_crashed`,
`stage_timeout`, `job_ceiling`, `disk_space_low`, `output_io`, `scratch_io`, `email_retry`, `internal_panic`; permanent:
`resource_unavailable` (every requested book is absent from the repository that holds it; a request whose language or resource the catalog does not have is *not* an error: it is left out of the document and `resource_not_in_catalog` is in the findings), `book_not_found`, `invalid_request`, `docx_input_rejected`, `core_rejected`, `resource_unreadable`,
`usfm_unreadable`, `worker_lost_repeatedly` (the job took workers down more than max attempts + 2 times).

## 6. Metrics (`GET /metrics`, Prometheus text 0.0.4) and what each alarms on

Counters live in Redis, so any API node shows the cluster's totals. Suggested alerts (thresholds are starting points):

| Metric | Alarm |
|---|---|
| `doc_store_up` | `== 0` for 1 min: Redis unreachable (new requests get 503; work resumes by itself). |
| `doc_queue_depth{state="queued"}`, `doc_queue_oldest_waiting_seconds` | Oldest waiting > 60 s for 5 min: not enough workers, or all stuck. |
| `doc_queue_depth{state="delayed"}` | Growing: jobs keep failing transiently (look at `doc_job_failures_total`). |
| `doc_workers_alive` | `< 1` (or fewer than deployed): no process is reporting. `doc_worker_up{worker=...}` names the missing one. |
| `rate(doc_job_failures_total[5m])` by `code` | `kind="transient"` bursts: an upstream is down (`catalog_unavailable`, `repo_unavailable`) or the writer is sick (`docx_render_failed`). `kind="permanent"` ones are request problems (`resource_not_found`) unless they spike. |
| `rate(doc_jobs_total{outcome="failed"}[15m])` | Any sustained rate: users are getting FAILURE. |
| `doc_stalled_recoveries_total` | Any increase: a worker died mid-job (OOM, SIGKILL, host loss). |
| `doc_stage_duration_seconds` (p95 by `stage`) | A stage far above its norm (docx: seconds; locate and provision: tens of seconds cold). |
| `doc_repo_clones_total` | A rate much higher than the number of distinct repositories per `ASSET_CACHING_PERIOD`: the clone lock is off or failing (`clone lock ... unavailable` in the log). |
| `doc_catalog_refresh_failures_total`, `doc_catalog_last_success_timestamp_seconds` | `time() - last_success > 900`: the data API has been unreachable for 15 min. |
| `doc_email_total{outcome="failed"\|"in_doubt"}` | SMTP trouble; the documents were delivered regardless. |
| `doc_cache_hits_total{kind}` | Informational (hit ratio). |
| `doc_worker_memory_peak_bytes{worker}` | A worker's high-water mark (its cgroup's `memory.peak`, else its own `VmHWM`) as of its last beat: compare with its container limit (`WORKER_MEM`, `WORKER_APPS_MEM`); within 10 % of the limit means the next big request is killed. It is a high-water mark, not a current value: it only goes down when the container restarts. |
| `doc_request_resources` (histogram by `kind`) | How heavy the requests are, in resources (language, book, resource type). A growing share above 400 means memory needs another look (`DOC_JOBD_MAX_RESOURCES` caps a request at 800). |

`GET /health/status` is DOC's `[{"status":"ok"}, 200]` tuple with more in the first element: `ready` and `problems` (Redis
unreachable, no live worker, disk nearly full), `redis`, `queue` (depth, `lag_s`), `processes` (each with `alive`, its docx pool,
its last catalog fetch), `catalog.last_success_unix_s`, `disk`. `status` stays `ok` while the process answers (liveness); use
`ready` for readiness.

## 7. Symptoms and what to do

| Symptom | Likely cause | Action |
|---|---|---|
| Requests get 503 `queue_unavailable` (with `Retry-After`) | Redis down or unreachable | Restore Redis. Nothing else: the API and workers retry with backoff and resume; polling keeps working after. If Redis lost its data see section 8. |
| 503 `disk_space_low` | Output filesystem below `DOC_JOBD_MIN_FREE_MB` | Free space (the janitor already deletes expired outputs; lower `ASSET_CACHING_PERIOD` or `DOC_JOBD_OUTPUT_GRACE_MS`), or enlarge the volume. Requests resume by themselves. |
| 501 `pdf_not_implemented` | `generate_pdf=true` on `POST /documents` while the API role has no PDF engine configured (`DOC_PDF_ENGINE`) | Set `DOC_PDF_ENGINE=auto` on **both** the API and the worker (the compose file does); a PDF request is accepted by the API only when it knows an engine exists. |
| Jobs stay `PENDING` | No live worker (see `doc_workers_alive`), or the queue is long, or the id is unknown (Redis lost its data) | Start workers; check `/health/status` `problems`. |
| Many `attempt failed (transient)` with `catalog_unavailable` | The data API is down | Nothing to do; jobs retry with jittered backoff up to `max` attempts over minutes; raise `DOC_JOBD_MAX_ATTEMPTS` for longer outages. Reads are served from the stale catalog for up to 24 h (`serving the stale catalog`). |
| A user says a document has a verse run into the previous one, a chapter with no verse numbers, a stray `<b>` or a merge-conflict line | the document's `<key>.findings.json` (a `findings` entry with `origin` source, codes `verse-number-glued`, `verse-number-bare`, `chapter-without-verse-markers`, `html-in-text`, `merge-conflict-marker`, or kitchen's `designator-malformed`, `verse-duplicate`, `chapter-gap` ...; list in `docs/L10N.md`, "Findings of the source text") | The defect is in the source repository's USFM, and DOC does not repair it (product decision): the finding names resource, repository, book, chapter, verse and a few samples. Send it to the owner of that repository. Nothing to restart or flush. |
| `repo_unavailable` | Git host down, repository missing (`Repository not found` is not retried within a request), or a clone timeout | Check the host; the stale copy is used when there is one, and the findings file of a document made from it says so (`repo_served_stale`, once for each repository). |
| `core_timeout` / `docx_render_failed` | A hung core child was killed at its deadline, or the writer panicked | If frequent, look at the document that triggers it (the log line has the key and request id); raise the deadline only for genuinely large books. |
| `stalled recoveries` increasing | Workers dying | Look for OOM kills (`dmesg`), reduce `DOC_JOBD_CONCURRENCY`. |
| A user says the email never came | `doc_email_total{outcome}` / the task status of the request | `email_not_sent` (refused for good) or `email_in_doubt` (an attempt died or lost the connection after the message was handed to the server: not resent, by design) is in the answer of that request's task status (`findings`, next to `result`), and the result page shows it to that requester. It is not in `<key>.findings.json`: that file belongs to the document and every request for the same document reads it. The mail server's answer is kept without the address. A findings file written by an earlier version can still hold such an entry: the next request for that document takes it out, and a file nobody asks for goes with the output expiry. |
| A user sees English book names (`Rom 12:18`) inside a non-English note, question or word | the document's `<key>.findings.json` | `english_book_name_in_source` (info; one per language, resource and book, with `count` and `samples`). DOC leaves the source text as written by design; the fix is in the tn, tq or tw resource (docs/L10N.md). |
| A user asks where the notes about their document come from, or the note is missing | the document's `<key>.findings.json` on the file server (`curl $FILES/<key>.findings.json`) | The result page shows that file's entries in plain words (docs/L10N.md, "Findings note"); no note means the file has no entries, is not there (404: DOC's own Python stack writes none), is not served with CORS (`Access-Control-Allow-Origin`), or is not a JSON list: the page hides all of these silently on purpose, so check the file first. A language that shows the English message has no draft or the stack runs `DOC_L10N_APPROVAL=required`. |

### Email, exactly

The email is sent after the document exists, once per **task** (the idempotency key is the task id; a second *request* for the
same document is a second email, a retry or a redelivery of the first is not). The store record goes `none -> sending -> sent`:
claimed before the SMTP conversation, confirmed after the server's final `250`. A refusal before the message was accepted
releases the claim and the job retries the step; no final answer after the message was handed over leaves the claim in place,
reports `email_in_doubt` and never sends again. So a crash can lose an email (reported) but cannot duplicate one.

### Replaying a failed job

A failed job keeps its record for 24 h (`DOC_JOBD_*` `result_ttl`). Its request is in the job hash. Read it, and the reason it failed:

```
docker compose exec valkey sh -c 'REDISCLI_AUTH="$(cat /secrets/redis_password_in_use)" valkey-cli HGET docjobs:job:<task_id> payload'
docker compose exec valkey sh -c 'REDISCLI_AUTH="$(cat /secrets/redis_password_in_use)" valkey-cli HGET docjobs:job:<task_id> failure'
```

Then post the payload again (a failure releases the in-flight claim, so the re-post is a new job):

```
curl -X POST localhost:5005/documents_docx -H 'content-type: application/json' -d '<payload>'     # /documents for an HTML job
```

`scripts/replay.sh <task_id>` does the same for the stack without Docker (`REDIS_PORT`, `API`; see "Run without Docker").

## 8. Recovering from a Redis loss

* **Restart with persistence (AOF everysec):** nothing to do. In the tests (`redis restart mid-run`): the running job finished on
  attempt 1, a queued job survived, the API answered typed 503 for the 1.5 s the server was down.
* **Data lost (no persistence, or the volume is gone):** the queue, job states, locks and counters are gone. Workers notice (lost
  leases, the consumer group is re-created automatically) and keep running; `/health/status` goes `ready: true` again at the
  next beat. Clients that were polling get `PENDING` for ids the new Redis does not know (as Celery does for unknown ids) and the
  UI keeps polling: ask users to resubmit, or restart the UI polling by resubmitting; a resubmission is a new job. Documents already
  in the output directory are cache hits. Verified by `losing_redis_without_persistence_loses_queued_state_but_the_service_heals`.
* **Redis unreachable for a long time:** jobs running at the time finish and keep trying to record their result for about 10 minutes;
  after that the lease lapses and the job is re-run when Redis returns (a second run is a cache hit if the document was placed).

## 9. Behind your own reverse proxy

The compose `gateway` is the proxy. Send the API name to its port 5005, the file name to 8089 and the web name to 8001, and pass `Host` through as received (the review deny list reads it: section 2, "Review mode"). Not exercised.

## 10. The Python oracle (CI only, not deployed)

`python/docx/` (the docx generator), `python/pdf_look.py`, `python/pdfcheck.py`, `python/tests/` and the goldens (`ci/docx_golden.py`, `ci/look_golden.py`) are
the specification the Rust crates are tested against. They run in CI only and are in **no image** (the `core.Dockerfile` build context does not contain `python/`).
Nothing at runtime calls them.

* **How CI compares the docx.** The jobs that make docx files on the stack start the worker with `DOC_JOBD_DUMP_PARTS=1`; afterwards CI copies every `<key>.docx` and
  `<key>.docx-job.json` out of the output volume and runs `python ci/docx_compare.py DIR --min N`: for each job it runs `gen_docx.build(parts, book_name, title1,
  title2, year)` and compares the package with the served docx **part by part** (same names, same order, every part byte-equal; the zip containers differ and are
  never compared). One line per key, exit 1 on any difference or when fewer than N jobs were found.
* **Locally**, against a stack started with `DOC_JOBD_DUMP_PARTS=1 docker compose up -d`:
  ```
  mkdir -p /tmp/jobs && docker run --rm -v doc-rs_output:/o:ro -v /tmp/jobs:/out alpine sh -c 'cp /o/*.docx-job.json /o/*.docx /out/'
  python3 ci/docx_compare.py /tmp/jobs --min 1
  ```
  `python -m pytest python/tests` (the PDF look tests need `weasyprint` importable), `python3 -I ci/docx_golden.py --check`, `python3 -I ci/look_golden.py --check`.
* **WeasyPrint** is the one Python thing in production: a pip package in a venv (`/opt/weasyprint`) in the worker image, called as the command `weasyprint` for the PDF fallback.
* **Rollback** is the previous image tag (section 0); there is no engine variable to flip.

## 11. Run without Docker

The service can run as plain processes, with a data API mirror and fake `git` that need no network. It is how the first shell (P6) was developed (`docs/planning/README.p6.md`) and it still shows the behaviours below. You need Linux, `git`, `python3` (3.10+), a C toolchain (for Valkey) and the pinned Rust toolchain. Not exercised in CI.

```bash
. ./env.sh                          # toolchain on the scratch volume; sets P6 to the repository root
bash scripts/fetch-kitchen.sh       # once: the pinned scripture-kitchen into _exp/kitchen
scripts/build-servers.sh            # once: Redis and Valkey from source into .p6env/ (skip it if you point REDIS_BIN at your own)
cargo build --release -p doc-jobd   # the binary is scratch/target/release/doc-jobd
. scripts/stack.sh && stack_up redis    # or: stack_up valkey; the API answers on http://127.0.0.1:8081
curl -s localhost:8081/health/status | python3 -m json.tool | head -20
```

To use the real catalogue and content host instead of the mirror and the fake `git`: `export DATA_API_URL=https://api.bibleineverylanguage.org/v1/graphql REAL_GIT=1` before `stack_up`. Stop everything with `stack_down`.

**1. A document job and its status strings.**

```bash
id=$(post_docx | tail -1 | python3 -c 'import json,sys; print(json.load(sys.stdin)["task_id"])')
watch_task "$id"
```
The states are `PENDING`, `Receiving request`, `Locating assets`, `Provisioning asset files`, `Parsing asset files`, `Assembling content`, `Converting to Docx`, then `SUCCESS` with the result name. The file is `scratch/stack/out/<result>.docx` (and `<result>.findings.json`); `post_html` does the same for `POST /documents`.

**2. Identical requests coalescing.**

```bash
body=$(jude_json '{"use_chapter_labels": true}')
pids=(); for i in 1 2 3 4 5 6 7 8; do post_docx "$body" | grep -iE '^x-doc-coalesced|task_id' & pids+=($!); done; wait "${pids[@]}"
```
One task id comes back eight times and seven responses carry `x-doc-coalesced: true`: one job, one run.

**3. A killed worker recovering.**

```bash
daemon_stop a; sleep 1.5; daemon_start a
body=$(jude_json '{"use_chapter_labels": true}'); id=$(post_docx "$body" | tail -1 | python3 -c 'import json,sys; print(json.load(sys.stdin)["task_id"])')
sleep 1; daemon_kill a                    # SIGKILL while the job runs (use a larger request if it already finished)
daemon_start b                            # a second worker (port 8082)
PORT_API=8082 watch_task "$id"            # the job finishes on attempt 2, a few seconds after the lease expires
$P6/.p6env/redis/bin/redis-cli -p 6399 HGET docjobs:job:$id attempt
```
The job completes once, with a valid docx (`attempt` is 2).

**4. The findings routes.**

```bash
curl -si localhost:8081/book_codes_for_lang/en | head -12                                  # the answer, plus X-Doc-Findings: N
curl -s  localhost:8081/findings/book_codes_for_lang/en | python3 -m json.tool | head -30  # {data, findings, mode}
```

**5. The typed 503 when the catalogue is down.**

```bash
mirror_down; daemon_start c               # a fresh process that has never had a catalogue
curl -si localhost:8083/book_codes_for_lang/es-419 | head -12   # 503 {"code": ..., "retryable": true} with Retry-After
mirror_up; daemon_stop c
```
A process that already holds a catalogue keeps answering from it (finding `catalog_served_stale` after the cache window: in the answer of the list routes, and in the findings file of a document made meanwhile).

**6. Metrics, PDF, email.**

```bash
curl -s localhost:8081/metrics | grep -E '^doc_(queue_depth|jobs_total|job_attempts_total|stage_duration_seconds_count|repo_clones_total|workers_alive)'
curl -si -X POST localhost:8081/documents -H 'content-type: application/json' -d "$(jude_json '{"generate_pdf": true, "generate_docx": false}')" | head -3
python3 -I scripts/fake_smtp.py --port 2525 &                       # a fake SMTP server that prints what it receives
daemon_stop a; sleep 1.5; daemon_start a SEND_EMAIL=true SMTP_HOST=127.0.0.1 SMTP_PORT=2525 SMTP_TLS=none
post_docx "$(jude_json '{"email_address": "translator@example.org", "use_chapter_labels": true}')" | tail -1
```
The PDF request answers a typed 501 `pdf_not_implemented` unless `DOC_PDF_ENGINE` is set when the daemon starts (with `prince` or the `weasyprint` command on the path). With Redis down (`kill $(cat scratch/stack/redis.pid)`), `post_docx` answers a typed 503 `queue_unavailable` with `Retry-After`, and the service resumes by itself when Redis is back.

## 12. Serving STET and Passages at other addresses

Optional. By default the browser reaches the three UIs on the gateway's port 8001 (`/passages` and `/_passages_app/` go to `frontend-passages`, `/stet` and `/_stet_app/` to `frontend-stet`, the rest to DOC's `frontend`) and the API on 5005, whose routes are `/stet/...` and `/passages/...`.

**The same paths on another host name** (for example a name for STET):

1. Point the new name at the gateway's ports 8001 (UI), 5005 (API) and 8089 (files). The gateway answers any name (`server_name _;`) and forwards `Host` as received, so it needs no change for the name itself.
2. `PUBLIC_BACKEND_API_URL` and `PUBLIC_FILE_SERVER_URL` are the addresses the **browser** calls. All three front ends read them at run time from the same compose variables, so one value serves the three apps. If STET and Passages must call a different API name from DOC's page, each service needs its own value in a `docker-compose.override.yml`; compose has no separate variable for it.
3. `BACKEND_CORS_ORIGINS` (a JSON array, matched exactly): add the origin of the new page (scheme, host and port). The default has only `http://localhost:8001` and `http://127.0.0.1:8001`.
4. Review mode: if the new name is a **production** name, add it to `DOC_REVIEW_DENY_HOSTS` (the list replaces the default, so keep `doc.bibleineverylanguage.org`) **and** to the two `map` blocks at the top of `containers/gateway/default.conf` (the gateway and the api refuse independently), rebuild the gateway image and recreate `api`. `ci/check_gateway_review_refuse.sh` checks it, but it names only `doc.bibleineverylanguage.org` and `doc-dev.walink.org`. If the name is not a production name, nothing is needed: review mode is on there.
5. TLS, DNS and the production reverse proxy are outside this repository.

**Different paths** (not `/stet` and `/passages`) are not a setting. Neither `svelte.config.js` has a base path; the prefix is in the route folders (`frontend-stet/src/routes/stet/`, `frontend-passages/src/routes/passages/`) and in the absolute links and `goto()` calls of those packages, in the asset directories `_stet_app` and `_passages_app` (`appDir` in the two `svelte.config.js` and the gateway locations), in the gateway's UI locations and the body limit for `/passages/document_docx`, in the compose health checks (`/passages` and `/stet`), in the API prefix of the two service crates, the OpenAPI documents in `contract/` and the generated clients (`npm run gen:api`), and in the tests (`e2e-ui/`, `frontend/tests/e2e/`, `tests/e2e/`, `e2e-native/catalogue.json`, `ci/smoke.sh`, `ci/check_gateway_review_refuse.sh`). `/l10n/review/...` and `?review=` do not depend on the paths.

**Not confirmed:** whether DOC's own front end links to `/stet` or `/passages` (no such link was found outside its own copies of those pages, which the gateway does not route to); the production proxy and whether the deployment's own compose file uses `containers/gateway/default.conf` unchanged; whether a new name should have its own analytics id (the one in `frontend-*/src/app.html` is fixed and does not depend on the host); and what the production names will be. Steps 1 to 4 were read from the files, not run.

## Measured: STET and Passages, Rust against Python (stage 8, CI run 47180050823, `bench/bench_apps.py`)

Both stacks on the same CI runner, same requests; Python is DOC's FastAPI stack. Seconds, median where noted.

| app | phase | Rust | Python | Python / Rust |
|---|---|---|---|---|
| STET | first request of a pair (clones the languages) | 33.3 | 83.6 | 2.5x |
| STET | first request of a second pair | 0.82 | 49.0 | 59.7x |
| STET | median of 3 new documents | 1.02 | 51.1 | 50.1x |
| STET | median of 3 repeats (cached) | 0.10 | 0.11 | 1.1x |
| STET | 3 at once, wall time | 2.6 | 87.0 | 33.9x |
| Passages | first request of a pair | 0.21 | 2.37 | 11.3x |
| Passages | first request of the second pair | 5.3 | 5.86 | 1.1x |
| Passages | median of 3 new documents | 0.21 | 0.21 | 1.0x |
| Passages | median of 3 repeats (cached) | 0.10 | 0.11 | 1.1x |
| Passages | 4 at once, wall time | 0.62 | 1.25 | 2.0x |

Worker memory after the run: Rust `worker-apps` 377 MiB (limit 2 GiB); Python worker 1.22 GiB (limit 15.6 GiB). One CI runner, one run: the shape (STET about 50 times faster per new document, Passages about equal on small documents) is the finding, not the decimals.
