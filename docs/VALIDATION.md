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

### Gate 1 — Offline unit and protocol tests

**Status:** Pending

**Command:**

```sh
cargo fetch --locked
cargo test --workspace --offline --locked
```

**Observed result:** Pending. Record pass/fail counts, any ignored/skipped
tests, and the exact commit tested. This gate covers offline unit and protocol
tests (CLI parsing, listfile/branch/locale/path safety, codecs, daemon
lifecycle/IPC, MCP JSON-RPC, malformed input); live WoW storage is not
required. The same offline test is configured in
`.github/workflows/ci.yml`.

### Gate 2 — Live dual-client CASC smoke

**Status:** Pending

**Scope:** exercise at least two client products/branches, including
`wow`/`wowf` (`forever`/`wowf`) and locale selection (`enUS`/`zhCN` where
available), for product/build resolution, open, lazy find,
verify/only-available, path and FileDataID read, grep, slicing, extract, BLP to
PNG, DB2 to JSON with DBD, and the compatible MCP tools (`casc_open`,
`casc_find`, `casc_read`, `casc_close`).

**Commands:** Pending final built-binary syntax. Record the exact CLI commands
and the MCP stdio handshake/tool calls used for each client fixture.

**Observed result:** Pending. For each client, record `buildNumber`, product,
branch, locale, commands run, and outputs (with expected listfile candidates
distinguished from verified-readable files). Client fixtures prepared for
validation are not v2 results until these commands actually run.

### Gate 3 — Matching-query benchmark

**Status:** Pending

**Scope:** compare the v2 binary's open, find, and read operations with the
supplied user baseline below using the same documented queries, fixture, and
cache state, with cold-no-daemon and warm-daemon conditions recorded
separately.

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

#### Measured legacy v1.4 reference (not a v2 result)

An independent legacy-baseline run recorded a diagnostic baseline of the Node
v1.4 binary at commit `da54d07` using an isolated archive. This is **not** the
supplied baseline above and **not** a v2 measurement; it is included so later
v2 runs have a concrete, public-safe reference point.

- **Fixture:** real local retail client, `buildNumber` 71586; storage argument
  `<WoW>\Data`.
- **Listfile:** `community-listfile.csv`, 156,791,961 bytes (149.53 MiB),
  2,320,768 non-empty rows, SHA-256
  `87DA20F122FC27AF8C305CAEE0610C5FD8A9D91E0CF17B4290E8D3AB5F5B5442`.
- **Condition:** fresh Node process per CLI call ("cold CLI"), OS page cache
  **warm** (not OS-cold); 3 repetitions.
- **Query:** `find --mask 'interface/addons/blizzard_framexml/mainline/*.lua'
  --branch retail --max-results 20` (with and without `--verify`); read
  `interface/tooltips/chatbubble.blp` to a file; read
  `interface/addons/blizzard_framexml/mainline/alertframes.lua`.
- **Observed results:** find returned 20, total_count 21, has_more true,
  listfile_matches 21; `--verify` marked 15/20 available. The two read
  artifacts were 132,244 bytes (BLP, SHA-256
  `f030d8d8bf1f250377a6c7128311d3fd9efeffa5be35902bff4c74438e1debad`) and
  33,619 bytes (text, SHA-256
  `269368ea141c6f934176803475515b6f9cd78d814308d1cee9a2ffdb2364cf2d`).

| Legacy v1.4 cold-CLI operation | Repetitions (ms) |
| --- | --- |
| `info` | 2745 / 2790 / 2844 |
| `find` | 3227 / 3261 / 3285 |
| `find --verify` | 3179 / 3194 / 3204 |
| `read` BLP to file | 2679 / 2719 / 2789 |
| `read` text | 2717 / 2723 / 2737 |

In-process phase timings from the same fixture (not cold-CLI measurements):
open 2770 ms, find 435 ms, find --verify 445 ms, read BLP 0.53 ms, read text
0.11 ms.

The supplied historical baseline (open 2922 ms, find 12852 ms, read 10.4 ms,
149.5 MB listfile) is a separate supplied datapoint. This warm-page-cache run
did not reproduce the 12852 ms find time; do not present the two as the same
query or cache state.

### Gate 4 — Independent static/dynamic review and SKILL-only fresh-agent simulation

**Status:** Pending

**Scope:** independent static source and license review plus dynamic runtime
review of engine behavior, CLI/MCP compatibility, path safety, codecs, daemon
lifecycle, and public documentation, with findings and resolution recorded.
Run a fresh-agent simulation that uses only `SKILL.md` (no private hints or
internal workflow docs) to perform a representative read/search/extract flow.
Reviewer identities may be kept in the private review record; only
public-safe conclusions belong here, with no private paths or credentials.

**Observed result:** Pending.

### Gate 5 — Docs, license, and CI readiness

**Status:** Pending

**Checks to run once the interface is final:**

- built binary `--help` and MCP `tools/list` match the documented CLI/MCP
  contract;
- README, SKILL, docs, and examples use portable public paths and no private
  machine paths, credentials, internal terminal names, or ticket identifiers;
- `LICENSE` is present (MIT) and `docs/THIRD_PARTY.md` covers every vendored
  component (including CascLib and its embedded zlib, SHA-1, OpenSSL/AES, MD5,
  and lookup3 notices) plus the Rust dependency inventory;
- CI workflow runs offline Cargo tests and Windows/Linux/macOS release builds
  as configured, uploads each binary with `LICENSE`, `docs/THIRD_PARTY.md`,
  `docs/THIRD_PARTY_RUST.md`, and `docs/licenses/**`, with the actual workflow
  status recorded;
- documentation link/path scan passes.

**Observed result:** Pending. A configured workflow is not a successful CI
run; record the run result or state that no run was executed. Local runtime
verification on Linux/macOS may be marked unavailable if those hosts are not
present, without claiming the hosted CI matrix ran.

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
| 2026-12-24 | Engine spike (informational) | `casc-storage` 0.4.3 compiled with `rustc`/`cargo` 1.100.1; `CascStorage::new` + `load_indices` against native `Data/wow` and `Data/wowf` roots | `OPEN_OK` for both, but `total_indices=0`, `total_archives=0`, `file_count=0`, `total_size=0` when product roots were passed directly (layout mismatch). Backend rejected; official CascLib fallback selected. Build proof pending; no gate claimed. |
| 2026-12-24 | Engine spike follow-up (informational) | Same `casc-storage` 0.4.3 with `indices` pointing at product root and `data` at `Data/data` | Loaded 16 index files (~1.9M `wow` / 1.66M `wowf` entries), but known `ekey`/`ckey` lookups failed `Entry not found` and parsed keys were malformed. Rejection upheld on lookup evidence; no gate claimed. |
| 2026-12-24 | Engine-only smoke (informational, partial) | `cargo test -p wow-casc --lib --offline --locked` against live roots | 2 library tests passed. `wow`/enUS build 71586 FileDataID 1349477: 133,219 bytes complete; `wow`/zhCN: 130,211 bytes complete; `wowf` build 71619 enUS/zhCN: 8,192-byte incomplete prefix with WDC5 signature. Engine-only; no CLI/MCP/security/daemon gate claimed. |
| 2026-12-24 | Engine probe update (informational, partial) | `cargo test --offline` in isolated probe target; ordinary `CascReadFile` retries smaller reads until first unreadable byte | `wow` 71586 `enUS` 133,219 / `zhCN` 130,211 bytes complete; `wowf` 71619 `enUS` 9,736 / `zhCN` 9,505 bytes incomplete; FileDataID 1349477 WDC5; locale masks 2/64, flags 3. No key recovery/bypass. Still engine-only, no release gate claimed. |
| 2026-12-24 | Engine probe mechanism clarification | Later full-size read evidence supersedes the earlier retry description | A single full-size `CascReadFile` returns success with the short local prefix (9,736/9,505 bytes) when the tail is locally unavailable. DB2 marks these `complete:false` with a warning; ordinary read/verify must not claim full-file content. |
