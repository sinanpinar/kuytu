#!/usr/bin/env python3
"""Compare the live OpenAPI document with the frozen golden contract.

The golden file (``openapi.golden.json``) was exported from the Python/FastAPI application and
is what the Next.js types are generated from. The Rust rewrite must not change that contract:
a different path, method or status-code set would silently break the frontend even while every
unit test passes (ADR-060).

Two modes:

* default — every operation the live server **does** expose must match the golden contract
  exactly. Unimplemented paths are reported as ``pending`` and do not fail the run. This is the
  mode an in-progress migration runs in.
* ``--require-complete`` — every golden path must exist too. This is the cutover gate (wave W10).

One check runs **before** either mode and needs no live server (``--routes-only`` runs only it):
every query parameter the contract declares must be **read by the router**. A path/method that
matches proves nothing about the filter behind it — ``GET /admin/orders?payment_flag=`` was
documented, accepted and ignored for months while this script printed "parity holds", because the
live document and the golden file carry the same declaration (ADR-111).

Usage:
    python3 backend/scripts/openapi_parity.py http://127.0.0.1:8001/openapi.json
    python3 backend/scripts/openapi_parity.py --live path/to/live.json --require-complete
    python3 backend/scripts/openapi_parity.py --routes-only

Exit codes: 0 = parity holds, 1 = a contract difference, 2 = the document could not be read.
"""

from __future__ import annotations

import argparse
import json
import re
import sys
import urllib.request
from pathlib import Path
from typing import Any

GOLDEN = Path(__file__).resolve().parent.parent / "openapi.golden.json"
API_SOURCES = Path(__file__).resolve().parent.parent / "crates" / "kuytu-api" / "src"
METHODS = ("get", "post", "put", "patch", "delete", "head", "options")


def load(source: str) -> dict[str, Any]:
    """Read an OpenAPI document from a URL or a file path."""
    if source.startswith(("http://", "https://")):
        with urllib.request.urlopen(source, timeout=30) as response:  # noqa: S310
            return json.load(response)
    return json.loads(Path(source).read_text(encoding="utf-8"))


def normalise_path(path: str) -> str:
    """Replace concrete ids so `/stories/{story_id}` and `/stories/{id}` compare equal."""
    parts = []
    for part in path.strip("/").split("/"):
        parts.append("*" if part.startswith("{") and part.endswith("}") else part)
    return "/" + "/".join(parts)


def operations(document: dict[str, Any]) -> dict[tuple[str, str], set[str]]:
    """Map (normalised path, method) → the set of status codes it documents."""
    result: dict[tuple[str, str], set[str]] = {}
    for path, item in document.get("paths", {}).items():
        for method in METHODS:
            operation = item.get(method)
            if not operation:
                continue
            codes = {str(int(code)) for code in operation.get("responses", {}) if code.isdigit()}
            result[(normalise_path(path), method)] = codes
    return result


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("url", nargs="?", help="live OpenAPI URL (or use --live)")
    parser.add_argument("--live", help="live OpenAPI file path")
    parser.add_argument("--golden", default=str(GOLDEN), help="golden contract path")
    parser.add_argument(
        "--require-complete",
        action="store_true",
        help="fail when a golden path is missing from the live document (cutover gate)",
    )
    parser.add_argument(
        "--routes-only",
        action="store_true",
        help="only run the source-level check (every declared query parameter is parsed)",
    )
    args = parser.parse_args()

    source = args.live or args.url
    if not source and not args.routes_only:
        parser.error("provide a live OpenAPI URL or --live PATH (or --routes-only)")

    try:
        golden_document = load(args.golden)
    except (OSError, json.JSONDecodeError) as error:
        print(f"could not read an OpenAPI document: {error}", file=sys.stderr)
        return 2
    golden = operations(golden_document)

    # The declaration and the implementation are two different facts; this one does not need a
    # running server, so it answers first.
    if not _declared_query_parameters_are_parsed(golden_document):
        return 1
    if args.routes_only:
        return 0

    try:
        spec = load(source)
        live = operations(spec)
    except (OSError, json.JSONDecodeError) as error:
        print(f"could not read an OpenAPI document: {error}", file=sys.stderr)
        return 2

    pending = sorted(set(golden) - set(live))
    migrated = sorted(set(live) & set(golden))
    unexpected = sorted(set(live) - set(golden))

    failures: list[str] = []
    supersets: list[str] = []

    for key in migrated:
        missing_codes = golden[key] - live[key]
        if missing_codes:
            failures.append(
                f"{key[1].upper()} {key[0]}: golden documents {sorted(missing_codes)} "
                f"but the live document does not (live: {sorted(live[key])})"
            )
        # A *documented superset* is not a break: FastAPI does not describe the 401/403 a
        # dependency raises, so the golden file is a lower bound. A client can only break when a
        # documented response disappears, which is what the check above catches.
        extra = live[key] - golden[key]
        if extra:
            supersets.append(f"{key[1].upper()} {key[0]}: +{','.join(sorted(extra))}")

    for key in unexpected:
        failures.append(f"{key[1].upper()} {key[0]}: not in the golden contract")

    if args.require_complete and pending:
        for key in pending:
            failures.append(f"{key[1].upper()} {key[0]}: missing from the live document")

    in_parity = len(migrated) - len(
        [failure for failure in failures if failure.startswith(tuple(m.upper() for m in METHODS))]
    )
    print(f"golden operations: {len(golden)}")
    print(f"live operations:   {len(live)}")
    print(f"migrated & in parity: {max(0, in_parity)}")
    if pending and not args.require_complete:
        print(f"pending (not yet implemented): {len(pending)}")
    if supersets:
        print(f"documented supersets: {len(supersets)}")

    if failures:
        print("\nCONTRACT DIFFERENCES:", file=sys.stderr)
        for failure in failures:
            print(f"  - {failure}", file=sys.stderr)
        return 1

    print("\nOpenAPI parity holds.")
    sys.stdout.flush()
    return 0 if _document_is_generatable(spec) else 1


def _document_is_generatable(spec: dict[str, Any]) -> bool:
    """Check the two properties a client generator needs, which the path comparison misses.

    Both of these were true for months while every other gate was green: five handlers shared an
    ``operationId``, and 75 of the 92 templated operations never declared their path parameter.
    ``openapi-typescript`` then emitted duplicate declarations and typed ``params.path`` as
    ``undefined``, so `npm run gen:api` could not be used at all (F-98, F-101).
    """
    problems: list[str] = []

    seen: dict[str, str] = {}
    for path, item in sorted(spec.get("paths", {}).items()):
        for method, operation in sorted(item.items()):
            if method not in METHODS or not isinstance(operation, dict):
                continue
            where = f"{method.upper()} {path}"

            operation_id = operation.get("operationId")
            if operation_id:
                if operation_id in seen:
                    problems.append(
                        f"{where}: operationId '{operation_id}' is already used by {seen[operation_id]}"
                    )
                else:
                    seen[operation_id] = where

            declared = {
                parameter.get("name")
                for parameter in operation.get("parameters", [])
                if parameter.get("in") == "path"
            }
            for name in _templated(path):
                if name not in declared:
                    problems.append(f"{where}: path parameter '{name}' is not declared")

    if problems:
        print("\nTHE DOCUMENT CANNOT BE GENERATED FROM:", file=sys.stderr)
        for problem in problems:
            print(f"  - {problem}", file=sys.stderr)
        return False
    print("Generated-client checks hold (unique operationIds, every path parameter declared).")
    return True


def _templated(path: str) -> list[str]:
    """The `{name}` placeholders in a path template."""
    return re.findall(r"\{([A-Za-z0-9_]+)\}", path)


def _parsed_query_names() -> set[str]:
    """Every query parameter name the router actually reads.

    Two shapes exist in this codebase, and both live under `crates/kuytu-api/src`:

    * a string-literal match arm — `"status" => status = Some(value)` — for the handlers that take
      `Query<Vec<(String, String)>>` and split the pairs themselves;
    * the fields of a struct used as `Query<T>`, including `RawPagination` (declared in
      `service/pagination.rs`), because serde does the splitting.

    The check is **name-level, not per-operation**: it proves a name is read somewhere in the API,
    not that the operation declaring it reads it. That is the honest limit of a static check that
    stops at the function boundary — `list_error_reports` hands its whole query to `list_kind`, and
    following that chain would need a real parser. It still catches the failure that matters most:
    a parameter that no code reads at all, which is what `?payment_flag=` was.
    """
    sources = "\n".join(
        path.read_text(encoding="utf-8") for path in sorted(API_SOURCES.rglob("*.rs"))
    )
    names = set(re.findall(r'"([a-z][a-z0-9_]*)"\s*=>', sources))
    for struct in set(re.findall(r"Query<\s*([A-Za-z_][A-Za-z0-9_]*)\s*>", sources)):
        body = re.search(rf"pub struct {struct}\s*\{{(.*?)\n\}}", sources, re.S)
        if body:
            names |= set(re.findall(r"pub\s+([a-z][a-z0-9_]*)\s*:", body.group(1)))
    return names


def _declared_query_parameters_are_parsed(document: dict[str, Any]) -> bool:
    """Fail when the contract promises a filter nothing implements (ADR-111).

    A path and a method can match perfectly while the parameter behind them is dropped on the floor
    (`_ => {}`), and both documents carry the declaration, so the comparison below cannot see it.
    An operator-facing filter that answers `200` with the unfiltered list is worse than no filter:
    it is trusted.
    """
    if not API_SOURCES.is_dir():
        print(f"cannot read the API sources at {API_SOURCES}", file=sys.stderr)
        return False

    parsed = _parsed_query_names()
    declared: dict[str, list[str]] = {}
    for path, item in sorted(document.get("paths", {}).items()):
        for method, operation in sorted(item.items()):
            if method not in METHODS or not isinstance(operation, dict):
                continue
            for parameter in operation.get("parameters", []):
                if parameter.get("in") == "query":
                    declared.setdefault(parameter["name"], []).append(f"{method.upper()} {path}")

    unread = {name: where for name, where in declared.items() if name not in parsed}
    if unread:
        print(
            "\nDECLARED BUT NEVER READ (a filter that answers 200 and changes nothing):",
            file=sys.stderr,
        )
        for name, where in sorted(unread.items()):
            print(f"  - {name}: declared by {', '.join(where)}", file=sys.stderr)
        print("  parse it in the router, or take it out of the contract", file=sys.stderr)
        return False

    print(f"Query parameters: {len(declared)} declared, every one is read by the router.")
    return True


if __name__ == "__main__":
    raise SystemExit(main())
