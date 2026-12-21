# Planning documents

These are the plans and records written while the Rust platform was built. They are kept so that a reviewer
can see why the code is as it is. They are history: where one differs from the tree, the tree is right, and
the current description is `README.md` and `docs/RUNBOOK.md`. Each file starts with its status.

## Reading order

| # | File | Written | Status | What it is |
|---|---|---|---|---|
| 1 | `P6-PLAN.md` | 2026-11-25 | done | Plan of the Rust shell (read endpoints, job runner, docx in a Python child process), item by item with the test that proved each. Compared with an earlier experiment of the same shell, which is kept here as history. |
| 2 | `README.p6.md` | 2026-11-25 | historical; the commands that still work are in `../RUNBOOK.md`, "Run without Docker" | How the P6 shell was run without containers. |
| 3 | `P7-PLAN.md` | 2026-11-25 | done; the architecture changed (the docx and the PDF moved into the Rust worker) | Plan of the full container stack and of the proof against DOC's own tests. |
| 4 | `FEEDBACK-ROUND-3.md` | 2026-11-30 | done | What was done for the product owner's items 11 and 12 (no table of contents; the PDF has the docx's look). |
| 5 | `STET-PASSAGES-SEAMS.md` | 2026-12-01 | stages 0 to 8 done | The decisions of stage 0 for moving STET and Passages to Rust; dependency rules (`ci/check_deps.py`) and the front-end fence (`ci/check_frontend_fence.py`). |
| 6 | `PYTHON-REMOVAL-PLAN.md` | 2026-12-03 | done another way | What removing the Python apps would touch; the Python platform is kept by tags instead. |

The dates are the dates of the first commit of each file in this history.

Stage notes that stay in `docs/` because they describe code that exists: `WORDTABLE-HELPERS.md`,
`PASSAGES-SVC-AND-UI.md`, `PASSAGES-LOOK-AND-EMAIL.md`, `STET-LOOK-AND-SCRIPTS.md`, and the decision notes
`AUGMENTED.md`, `RESOURCE-FALLBACK.md`, `VERSE-NUMBERS.md`, `VERSIFICATION.md`, `L10N.md`.
The block "For the pull request description" in `AUGMENTED.md` is about the `zh_cuv` licence, which is not
confirmed; it is not to be pasted anywhere without that sentence being checked first.

## Evidence

* `../COMPARISON.md`: measurements and pass tables of P6 and P7 (their numbers are of that time: Python
  worker, 8-container stack), and the product decisions made since (book names, links in notes, ...).
* `../../results/`: the P6 sample outputs the Rust tests read (`shapes.json`, `sample-html-*`) and `seam-cost.json`.
* `../../bench/`: `bench.py` (the shell benchmark harness, CI marker `[bench]`), `bench_apps.py` (STET and
  Passages, Rust against Python, CI job `bench-apps`), `summarize.py`.
* Golden and oracle tests: `../../fixtures/` (pinned inputs), `../../python/` (the Python docx and PDF
  oracles and their tests, CI only), `../../ci/` (comparisons: `docx_compare.py`, `passages_lc.py`, `stet_lc.py`).
  `../../ci/gen_passages_oracle.py` is the generator of `fixtures/stet-passages/passages_oracle.json.gz`;
  it is not run by CI, and is kept as that fixture's provenance.
* The Python platform: the tags `platform-python-upstream-2026-12-14` and `python-platform-ci-baseline`;
  `bash ci/fetch-python-platform.sh` extracts the second into `python-platform/` (not tracked).
