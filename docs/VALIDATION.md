# Validation and Evidence

This file records reproducible evidence for `wow-casc` v2. It is a log of
observed commands, not a marketing summary.

**Current status:** the release evidence gates below are still **pending**.
No remote CI run, dual-client smoke run, benchmark, independent review, or
engine-spike result has been accepted into this document yet. Only fill a row
from a command that actually ran against the stated build; leave it pending or
blocked when evidence is unavailable.

## Evidence rules

- Record the command, the build/version, the client build number and
  product/branch/locale where applicable, and the observed result.
- Use portable, public paths in records (for example `<WoW>/Data`). Do not
  commit private machine paths, credentials, or private workspace references.
- A listfile match is a candidate until verified against the active CASC
  storage. Do not report candidate checks as file reads.
- Performance numbers are measurements only when produced by a recorded run.
  The user-supplied baseline in the benchmark section is labelled separately
  and is not a v2 result.
- Passing unit tests or release builds do not imply live-client coverage.

## Environment record

Fill this once for the release evidence run:

| Field | Value |
| --- | --- |
| `wow-casc` version | Pending |
| Rust/toolchain version | Pending |
| OS / architecture | Pending |
| Storage fixture (`<WoW>/Data`) | Pending (public label only) |
| Client builds (product/branch/locale) | Pending |
| Listfile source/version | Pending |
| Cache state (cold/warm, offline) | Pending |

## Five mission evidence gates

### Gate 1 — Offline tests and build

**Status:** Pending

**Command:**

```sh
cargo fetch --locked
cargo test --workspace --offline --locked
```

**Observed result:** Pending. Record pass/fail counts, any ignored/skipped
tests, and the exact commit tested. The same offline test is configured in
`.github/workflows/ci.yml`; live WoW storage is not required.

### Gate 2 — Dual-client CASC smoke

**Status:** Pending

**Scope:** exercise at least two client products/branches, including the
`forever`/`wowf` path where available, for product/branch resolution, open,
lazy find, verify/only-available, path and FileDataID read, slicing, extract,
and the four compatible MCP tools (`casc_open`, `casc_find`, `casc_read`,
`casc_close`).

**Commands:** Pending final built-binary syntax. Record the exact CLI commands
and the MCP stdio handshake/tool calls used for each client fixture.

**Observed result:** Pending. For each client, record `buildNumber`, product,
branch, locale, commands run, and outputs (with expected listfile candidates
distinguished from verified-readable files).

### Gate 3 — Benchmark

**Status:** Pending

**Scope:** compare the v2 binary's open, find, and read operations with the
supplied user baseline below, using one documented harness and the same
recorded fixture/cache state for all measured v2 runs.

| Metric | Supplied baseline (user-provided; not measured in this repository) | v2 measured | Status |
| --- | ---: | ---: | --- |
| Open | 2,922 ms | Pending | Pending |
| Find | 12,852 ms | Pending | Pending |
| Read | 10.4 ms | Pending | Pending |

**About the supplied baseline:** these three numbers were supplied by the user
as a reference baseline (open 2922 ms, find 12852 ms, read 10.4 ms). The
repository does not claim their hardware, client build, corpus size, cache
state, or exact commands, and they must not be presented as v2 measurements or
as an independently reproduced A/B comparison.

**To record with the v2 measurement:** exact harness command, repetitions and
summary statistic, warm/cold daemon cache state, storage/client build, OS and
storage device, and whether listfile decoding/IO dominated. Until recorded,
leave the v2 cells pending.

### Gate 4 — Independent review

**Status:** Pending

**Scope:** independent review of engine behavior, CLI/MCP compatibility, path
safety, codecs, daemon lifecycle, and public documentation, with findings and
resolution recorded. Reviewer identities may be kept in the private review
record; only public-safe conclusions belong here, with no private paths or
credentials.

**Observed result:** Pending.

### Gate 5 — Open-source docs and CI readiness

**Status:** Pending

**Checks to run once the interface is final:**

- built binary `--help` and MCP `tools/list` match the documented CLI/MCP
  contract;
- README, SKILL, docs, and examples use portable public paths and no private
  machine paths or credentials;
- `LICENSE` is present (MIT) and `docs/THIRD_PARTY.md` covers every vendored
  component (including CascLib if vendored);
- CI workflow runs offline Cargo tests and Windows/Linux/macOS release builds
  as configured, with the actual workflow status recorded;
- documentation link/path scan passes.

**Observed result:** Pending. A configured workflow is not a successful CI
run; record the run result or state that no run was executed.

## Repository hygiene

**Status:** Pending

Recorded at release time:

- working tree clean after atomic commits (`git status --short` empty);
- `master` unchanged from the recorded base commit;
- feature branch contains the expected diff and no generated artifacts or
  private files;
- no push or merge performed as part of local validation.

## Evidence log

Append dated entries as commands are executed. Never rewrite an earlier
observation; supersede it with a new entry and explain changed conditions.

| Date | Gate/check | Command or artifact | Result |
| --- | --- | --- | --- |
| 2026-12-24 | Initial documentation | Legacy Node API and tests inspected before v2 rewrite | Informational only; no v2 gate claimed |
