"""The native suite against DOC's own pytest run of the same tests: same pass/skip table, every test mapped.

    python ci/native_parity.py --pytest <dir with junit files> --native <dir with junit files> [--out parity.md] [--mapping mapping.tsv]

Both directories hold junit XML (pytest: the CI's three groups; native: the one file `doc-e2e run --junit` wrote). A test is the pair (test file, test name
with its parameters). Output: totals for each side, then every test whose outcome differs or that only one side has, then (to `--mapping`) the
whole mapping, one line per test. A module that pytest skips as a whole is one line with no test name (pytest reports it per group): it is listed apart,
the native suite has nothing to run for it. Exit 1 on any difference, on a junit file that cannot be parsed and on a side with fewer than `--min` (default 1) tests. Reads the junit through `e2e_table.load`. mypy --strict clean, no typing.Any.
"""

from __future__ import annotations

import argparse
import sys
from pathlib import Path

import e2e_table

WHOLE = "(module skipped as a whole)"


def split(results: dict[str, e2e_table.Outcome]) -> tuple[dict[str, e2e_table.Outcome], dict[str, e2e_table.Outcome]]:
    tests = {k: v for k, v in results.items() if WHOLE not in k}
    modules = {k: v for k, v in results.items() if WHOLE in k}
    return tests, modules


def tally(results: dict[str, e2e_table.Outcome]) -> tuple[int, int, int]:
    vals = list(results.values())
    return (sum(o.status == "passed" for o in vals), sum(o.status == "failed" for o in vals), sum(o.status == "skipped" for o in vals))


def render(pytest_all: dict[str, e2e_table.Outcome], native_all: dict[str, e2e_table.Outcome]) -> tuple[str, str, bool]:
    py, py_modules = split(pytest_all)
    na, _ = split(native_all)
    names = sorted({*py, *na})
    differ = [n for n in names if (py.get(n) or e2e_table.Outcome("absent", "")).status != (na.get(n) or e2e_table.Outcome("absent", "")).status]
    pp, pf, ps = tally(py)
    np_, nf, ns = tally(na)
    lines = [
        "| | passed | failed | skipped | tests |",
        "|---|---:|---:|---:|---:|",
        f"| DOC's pytest (tests/e2e/doc) | {pp} | {pf} | {ps} | {len(py)} |",
        f"| native suite (doc-e2e) | {np_} | {nf} | {ns} | {len(na)} |",
        "",
        f"Tests mapped one to one: {len(names) - len(differ)} of {len(names)}. Modules pytest skips as a whole (one line per group, no test inside): "
        f"{len({k.split('::')[0] for k in py_modules})} modules ({', '.join(sorted({k.split('::')[0] for k in py_modules}))}); the native suite has nothing to run for them.",
        "",
        f"### Tests whose outcome differs, or that only one side has ({len(differ)})",
        "",
        "| test | pytest | native | native detail |",
        "|---|---|---|---|",
    ]
    for n in differ:
        a, b = py.get(n), na.get(n)
        lines.append(f"| {n} | {a.status if a else 'absent'} | {b.status if b else 'absent'} | {(b.detail if b else '').replace('|', '/')[:150]} |")
    mapping = "test\tpytest\tnative\n" + "".join(f"{n}\t{py[n].status if n in py else 'absent'}\t{na[n].status if n in na else 'absent'}\n" for n in names)
    return "\n".join(lines) + "\n", mapping, not differ


def enough(pytest_all: dict[str, e2e_table.Outcome], native_all: dict[str, e2e_table.Outcome], minimum: int) -> str:
    """Why the comparison cannot be trusted ('' when it can): a side with fewer than `minimum` tests (no junit read, a run killed before it wrote one) makes
    "0 of 0 tests mapped" look like a match."""
    problems = []
    for label, side in (("pytest", pytest_all), ("native", native_all)):
        n = len(split(side)[0])
        if n < minimum:
            problems.append(f"the {label} side has {n} test(s), fewer than the {minimum} required: no junit file was read, or the run wrote none")
    return "; ".join(problems)


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--pytest", type=Path, required=True)
    ap.add_argument("--native", type=Path, required=True)
    ap.add_argument("--out", type=Path)
    ap.add_argument("--mapping", type=Path)
    ap.add_argument("--min", type=int, default=1, help="the fewest tests each side must have: a side with fewer (no junit file, an empty one) is an error, not a match of nothing with nothing")
    a = ap.parse_args()
    try:
        pytest_all, native_all = e2e_table.load(a.pytest), e2e_table.load(a.native)
    except e2e_table.JunitError as e:
        sys.stderr.write(f"native_parity: {e}\n")
        return 1
    too_few = enough(pytest_all, native_all, a.min)
    if too_few:
        sys.stderr.write(f"native_parity: {too_few}\n")
        return 1
    text, mapping, same = render(pytest_all, native_all)
    if a.out:
        a.out.write_text(text, encoding="utf-8")
    if a.mapping:
        a.mapping.write_text(mapping, encoding="utf-8")
    sys.stdout.write(text)
    return 0 if same else 1


if __name__ == "__main__":
    raise SystemExit(main())
