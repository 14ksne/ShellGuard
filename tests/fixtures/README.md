# Rule fixtures

Minimal inputs for the 14 rules listed in `CLAUDE.md` (EF-07): for each rule,
one case that must trigger it and one safe counterpart that must not.

These files are test data. They are only read as text: never execute, source
or `chmod +x` them (EF-02). `tests/fixtures.rs` checks that none is executable.

## Layout

```
tests/fixtures/
├── vulnerable/<RULE-ID>/   the rule must fire
└── safe/<RULE-ID>/         the rule must not fire
```

Each rule folder holds a `Dockerfile`, a Bash script (`*.sh`), or both when the
rule links the two (X-004, X-005). The script names match the `COPY` sources of
the Dockerfile in the same folder.

## Header (line 1 of every file)

```
# shellguard-fixture: rule=<RULE-ID> expect=<fire|clean>[ also=<RULE-ID>[,<RULE-ID>...]]
```

- `rule`: the ID of the folder the file is in.
- `expect`: `fire` under `vulnerable/`, `clean` under `safe/`.
- `also` (optional): other rules that may also be reported on this fixture,
  because the case cannot be written without them. It never repeats `rule`.
- Fields are separated by one space, in this order. Every file of a folder
  has the same header.

Examples:

```
# shellguard-fixture: rule=X-004 expect=fire also=B-002
# shellguard-fixture: rule=X-004 expect=clean also=B-002
# shellguard-fixture: rule=B-001 expect=clean
```

A rule test may only rely on this: on a `fire` fixture the rule reports at
least one finding, on a `clean` fixture it reports none. Rules other than
`rule` and those in `also` should not fire, but the header does not promise it.

Because line 1 holds the header, scripts have no shebang: the `.sh` extension
makes them Bash (`docs/decisions.md` §3).

## Project conventions

- **X-004 "dangerous pattern"**: the specification does not define it. For
  this project, it means any pattern matched by a B rule (B-001 to B-006).
  The X-004 fixtures use `rm -rf "$CACHE_DIR/"` (B-002); the safe fixture
  keeps the same script and only moves `USER` before the `RUN`.
- **Non-root final stage**: every Dockerfile except `vulnerable/D-001` ends
  with a non-root `USER`, so D-001 does not fire everywhere.
- **Fake secrets only**: any secret value contains `EXAMPLE` or `FAKE`
  (e.g. `AKIAIOSFODNN7EXAMPLE`, the example key from the AWS documentation).
- **Supported syntax only**: no Dockerfile heredocs, `COPY` wildcards,
  `COPY --from`, `ADD` from a URL, `source`, `trap` or `${!x}`. Those are known
  limits, not supported cases.
- **No syntax errors**: `tests/fixtures.rs` parses every file with its grammar
  and fails on any `ERROR` or `MISSING` node.
