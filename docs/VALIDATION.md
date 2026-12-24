# Validation and Evidence

This file records reproducible evidence for `wow-casc` v2. It is a log of
observed commands, not a marketing summary.

**Current status:** final optimized candidate source
`7e54e3a84cd9e6268a6bca0fef88665ec42b1dfe`, Windows release SHA-256
`07BC687B4D471FC7F151B419FAC91A58A79EA072BCCFDE3B46BD4CC1E70A4BAD`
(7,495,680 bytes). Independent evidence at this freeze: Gate 1 **PASS**
(71/71 offline tests, fmt/clippy/release, rebuilt Gate-1 EXE hash recorded
separately), Gate 2 **PASS** (85/85 checks across six suites plus 8 wrapper
checks), Gate 3 timed
benchmark **all five targets met** (cold `find` 123.01 ms; warm
`find`/`find --verify`/`read`/`grep`/`db2` 14.80/15.42/16.51/23.71/25.92 ms),
and Gate 4 independent static plus fresh SKILL-only walkthrough PASS. Gate 5
is accepted for baseline commit `9c907b71df6a934afcd2b6939388a6a43bab8b13`:
independent static whole-app acceptance READY (no remaining concrete P1/P2),
independent final G5 12/12, package verification 11/11, packaged EXE moved-run/PE 7/7,
and packaged MCP 19/19. Hosted CI and Linux/macOS runtime were **not** executed.
Pre-optimization `172cdbf` evidence is retained below as a clearly marked
historical snapshot. Only fill a row from a command that actually ran against
the stated build.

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

Observed for the final combined candidate and historical runs:

| Field | Value |
| --- | --- |
| `wow-casc` version | 2.0.0 |
| Final optimized candidate | source commit `7e54e3a84cd9e6268a6bca0fef88665ec42b1dfe`; delivery Windows release SHA-256 `07BC687B4D471FC7F151B419FAC91A58A79EA072BCCFDE3B46BD4CC1E70A4BAD` (7,495,680 bytes); Gate-1 independent rebuild SHA-256 `bf3a5183c3bcb1dae6ff1bd878466b5954618b5c945c1472c073348d094f7467` (same source snapshot `ff82baa5…`, distinct executable) |
| Pre-optimization historical snapshot | source commit `172cdbf0c4206a51d4b1980741a400fed33fbc3e`; Windows release SHA-256 `2CDBB645D26762AEB1EF6A69F41A402DAE39B5816AF673FC3C46D36141C773CC` |
| Rust/toolchain version | rustc 1.100.1 (`20ddd0171`, 2026-11-25), cargo 1.100.1 |
| OS / architecture | Windows x64 verified; Linux/macOS runtime unexecuted; hosted CI unexecuted |
| Storage fixture (`<WoW>/Data`) | Local WoW installation; products `wow` build 71586 and `wowf` build 71619 |
| Client builds (product/branch/locale) | `wow` 71586 / `wowf` 71619, `enUS` and `zhCN`; optimized Gate 2 PASS (85/85 checks) |
| Listfile source/version | `community-listfile.csv` (156,791,961 bytes; SHA-256 `87DA20F122FC27AF8C305CAEE0610C5FD8A9D91E0CF17B4290E8D3AB5F5B5442`; 2,320,768 non-empty rows); local copy or fixed official download |
| Cache state (cold/warm, offline) | Gate 3 optimized cold (`--no-daemon`) and warm-daemon benchmarks recorded; OS page cache warm, not OS-cold; offline paths covered by tests/Gate 2 |

## Final optimized candidate — five mission gates

### Gate 1 — Offline unit and protocol tests

**Status:** Passed — independent validation 10/10 at source `7e54e3a`
(71/71 workspace tests)

**Commands:**

```sh
cargo fetch --locked   # fetch locked dependencies once
cargo test --workspace --locked --offline
```

**Observed result:** Independent validation used an immutable 251-file snapshot
of source `7e54e3a` (snapshot tree `ff82baa56dc77837cb2191ab7f4167767d378882`,
manifest tree SHA-256 `e91315b2349c2158ed06fa55df1d8b71b50aeda6d242ec9a5af2a65e9f5230e0`)
on Windows x64 with rustc/cargo 1.100.1. Result: **71 passed, 0 failed,
0 ignored** — root library 10, root main 8, CLI integration 6, codecs 25, IPC
unit 17, IPC transport integration 5; doc-tests 0. Workspace `cargo fmt`,
`cargo clippy --all-targets -- -D warnings`, and
`cargo build --release --locked --offline` passed. Targeted MCP/cache/path/
no-clobber regressions passed 4/4. The independent Gate-1 rebuilt executable
SHA-256 is `bf3a5183c3bcb1dae6ff1bd878466b5954618b5c945c1472c073348d094f7467`
(same source snapshot, distinct from delivered EXE `07BC…`; hashes are not
conflated). An initial deep-scratch CMake/FTK1011 configuration failure was a
path-length infrastructure issue resolved by a shorter scratch target without
source or configuration changes; it was superseded by the passing run above.
The 71 Cargo workspace tests ran offline and locked without live WoW storage;
the targeted 4/4 regression harness includes live-storage extraction/safety
checks. Hosted CI was not run.
Process limit retained: an early development test inherited the host default
TEMP/TMP; subsequent development and all final independent runs scoped
TEMP/TMP and target paths to task scratch, so no recorded result above relies
on the default temp directory.

### Gate 2 — Live dual-client CASC smoke

**Status:** Passed — independent validation 85/85 checks across six suites plus
8 wrapper checks on published EXE
`07bc687b4d471fc7f151b419fac91a58a79ea072bccfde3b46bd4cc1e70a4bad`
(size 7,495,680 bytes, unchanged before/after run)

**Commands exercised:** Published release executable against real `wow` build
71586 and `wowf` build 71619 in `enUS` and `zhCN`: `products`, `info`, `find`,
`find --verify`/`--only-available`, `grep`, `read` by path/FileDataID,
`verify`, `blp`, `read --convert png`, `extract --convert png`, raw `extract`,
`db2` (named + generic + offline), MCP stdio initialize/`tools/list`/tool
calls, path-safety cases, Unicode path variants, moved-executable and PE import
checks.

**Observed results:**

- **Core (29/29):** `products` reported `wow` 71586 / `wowf` 71619 with
  `enUS`/`zhCN`; `info` passed all four product/locale combinations; `find`
  returned 20 / total_count 21; `find --verify` metadata check marked 15
  available / 5 unavailable and `--only-available` returned 16; `grep` found
  `GetInstanceInfo` in 2/2 files and `SecretWhen` with 247 hits across 22 files.
- **Reads/PNG/DB2:** BLP read by path and FileDataID (including `wowf`) matched
  SHA-256
  `f030d8d8bf1f250377a6c7128311d3fd9efeffa5be35902bff4c74438e1debad`;
  incomplete `wowf` raw reads were rejected (non-partial semantics).
  `read --convert png` and `blp` produced identical 7,914-byte PNG
  (IHDR 128×256, bit depth 8, color type 6; CRC and RGBA SHA-256 starting
  `43ea5ad2` exact). Named-DBD `db2` passed 8 combinations / 6,716 real rows
  with 0 field mismatches (layouts `D43AFAC3`/`24A16AD3`; `zhCN` `Map` ID 0
  `东部王国`, `MapDifficulty` ID 7 `需要达到至少11级才能进入。`).
- **Generic/offline DB2 (13/13):** Empty offline DBD cache across all 8
  combinations returned 6,716 generic rows with `schemaSource: "generic"`,
  `schemaAvailable: false`, raw `field_N`, and `fieldStorage`; `wow` full
  1,201/1,940 rows, `wowf` 75/142 accessible of 81/146 declared with
  `complete: false` and warnings; filter, limit, empty-cache and invalid-table
  behaviors passed. Sparse generic input remains explicitly unsupported.
- **Extraction/safety (10/10):** Path/FileDataID/manifest `--convert png`
  produced pixel-exact PNGs and preserved raw extraction when conversion was
  not requested; mixed partial failure exited nonzero with per-entry errors;
  no-clobber, traversal/drive/stream escapes, directory junction and NTFS
  hard-link `--force` protections preserved external sentinel files.
- **Unicode/portability (7/7):** ASCII vs Unicode storage/listfile/DBD/output
  paths produced identical results for find/read/PNG/grep/db2. The moved
  executable worked from an empty directory. PE imports were OS-only
  (`kernel32`, `api-ms-win-core-synch-l1-2-0`, `advapi32`, `bcryptprimitives`,
  `WS2_32`, `ntdll`), with no VCRUNTIME/MSVCP/CascLib/Node DLLs.
- **MCP (19/19):** All 8 tools/schemas, unique handles and idempotent close,
  text/binary/truncation, find verify, grep, `zhCN` DB2, PNG extract,
  operational `isError` vs `-32602`/`-32601`/`-32600`/`-32700` distinction, and
  parse-error recovery (exit 0) passed. The six suite totals are
  29+13+10+7+19+7 = 85 checks (plus 8 combined-wrapper checks), all passing.
  No key recovery or bypass is claimed.

### Gate 3 — Matching-query benchmark

**Status:** Passed — timed benchmark on published EXE `07BC…`, 5 repetitions;
all five targets met (cold `find` ≤200 ms; all warm operations ≤30 ms)

**Method:** Published Windows release executable
(`07bc687b4d471fc7f151b419fac91a58a79ea072bccfde3b46bd4cc1e70a4bad`),
unchanged before/after; default daemon stopped after run. "Cold" is a fresh CLI
process with `--no-daemon` (OS page cache **warm**, not OS-cold); "warm" is a
fresh CLI process using a transparent daemon prewarmed once per operation.
Listfile: 156,791,961 bytes, SHA-256
`87da20f122fc27af8c305caee0610c5fd8a9d91e0cf17b4290e8d3ab5f5b5442`.
Values are median `[min–max]` milliseconds; all 10 runs per operation had exit
status 0, empty stderr, and byte-identical cold/warm output; the read output
file SHA-256 was `f030d8d8…` on every run.

| Metric | Supplied baseline (user-provided; reference only) | v2 cold `--no-daemon` median `[min–max]` | v2 warm-daemon median `[min–max]` | Validation target |
| --- | ---: | ---: | ---: | --- |
| Open (info) | 2,922 ms | Not separately benchmarked | — | — |
| Find | 12,852 ms | 123.01 ms `[120.74–129.42]` | 14.80 ms `[14.61–16.68]` | cold PASS <200 ms; warm PASS <30 ms |
| Find --verify | — | 2,758.77 ms `[2,758.63–2,808.64]` | 15.42 ms `[14.74–16.17]` | warm PASS <30 ms |
| Read (BLP) | 10.4 ms (Lua, user-supplied) | 2,660.55 ms `[2,635.59–2,671.54]` | 16.51 ms `[15.48–16.91]` | warm PASS <30 ms |
| Grep | — | 2,784.50 ms `[2,761.75–2,803.48]` | 23.71 ms `[23.37–25.68]` | warm PASS <30 ms |
| DB2 | — | 2,683.52 ms `[2,632.70–2,705.54]` | 25.92 ms `[25.24–28.80]` | warm PASS <30 ms |

**Portable reproduction commands (five exact timed queries):** use
`<WoW>/Data`, `<listfile>`, `<out.blp>`, and `<dbd-cache>` placeholders. Add
`--no-daemon` for the cold condition; omit it with a prewarmed daemon for warm.
The common prefix is `wow-casc --storage '<WoW>/Data' --product wow --locale
<locale> --offline --json`.

```sh
# 1 find (locale enUS)
wow-casc --storage '<WoW>/Data' --product wow --locale enUS --offline --json \
  find --mask 'interface/addons/blizzard_framexml/mainline/*.lua' \
  --branch retail --listfile '<listfile>' --max-results 20

# 2 find --verify (same arguments plus --verify)
wow-casc --storage '<WoW>/Data' --product wow --locale enUS --offline --json \
  find --mask 'interface/addons/blizzard_framexml/mainline/*.lua' \
  --branch retail --listfile '<listfile>' --max-results 20 --verify

# 3 read BLP to a file
wow-casc --storage '<WoW>/Data' --product wow --locale enUS --offline --json \
  read --path 'interface/tooltips/chatbubble.blp' --output '<out.blp>' --force

# 4 grep
wow-casc --storage '<WoW>/Data' --product wow --locale enUS --offline --json \
  grep --pattern GetInstanceInfo \
  --mask 'interface/addons/blizzard_apidocumentationgenerated/*.lua' \
  --listfile '<listfile>' --max-matches 50

# 5 db2 (locale zhCN)
wow-casc --storage '<WoW>/Data' --product wow --locale zhCN --offline --json \
  db2 --fdid 1349477 --table Map --dbd-cache-dir '<dbd-cache>'
```

**Cold/warm output SHA-256 parity:** find
`8beff840d553fcd32681cf9797345f68bfcbfe939afb9350104a5c42d7864b9c`;
find --verify
`2cfaaa381bf34c5e8e7adc4b489979862259132cfd1eb8b7e4fdac6a259cccb6`;
read stdout
`8096d97478cc5929d104b76d5a2f3df26bb628cb3c0d76ddf85107e8c498dbf9`
(output file `f030d8d8bf1f250377a6c7128311d3fd9efeffa5be35902bff4c74438e1debad`
on all runs); grep
`2d90bd3d4710694a64f2dfca2573f9bbe3b273be22f08fa6a7ac04185a5073f8`;
db2 full output (729,872 bytes)
`7f509a1297d5db3dd3b68af2d0dad343f7caa24fd0456a4f200b444f4dfc6cbd`.

**Non-timed daemon/cache checks:** 41/41 varied-query checks (distinct
masks/limits/context, literal/case sensitivity, truncation, DB2
filter/limit/product/locale isolation, listfile add/remove and same-size
replacement freshness, cold/warm byte equality) and 11/11 raw-JSON checks
(autostart, exact JSON bytes, null/BLP exactness, full Map 729,872 bytes
SHA-256 `7f509a12…`, operation error exit 1 with empty stdout, partial-extract
exit 1 parity, no-clobber, clean daemon stop) passed. Read-only inspection
confirmed no spike-created `indices`/`data` directories remained under the WoW
product roots.

**About the supplied baseline:** open 2,922 ms, find 12,852 ms, and read
10.4 ms were supplied by the user as reference numbers; the supplied read value
is a **Lua** read, whereas the v2 benchmark row measures a **BLP** asset read,
so those read figures are not a same-asset comparison. Their hardware, client
build, corpus, cache state, and exact commands are not claimed, and none of the
supplied values is an independently reproduced A/B comparison. The validation
target column comes from the validation plan, not the supplied baseline. The
measured legacy v1.4 diagnostic baseline is retained below in the historical
section and is not a v2 result.

### Gate 4 — Independent static/dynamic review and SKILL-only fresh-agent simulation

**Status:** Passed — independent static/license acceptance at source `7e54e3a`
and fresh SKILL-only walkthrough PASS (no blockers) on delivered EXE `07BC…`

**Observed results:**

- **Static/license review:** reviewed source `7e54e3a`, CODEC `90f7b76`, IPC
  `f632b275`, cache `a5e3f28`, and vendor 83 files byte-identical to official
  CascLib `52f2edcf…`; no remaining concrete P1/P2. Review is source-readonly
  and executed no builds/tests.
- **Fresh SKILL-only walkthrough:** a fresh agent using only `SKILL.md`
  (SHA-256 `7B4A0ABB4304FEBD89B7FDC2C398093DF1B765977ADD29D7B2F1746E3BF09D00`)
  completed the full CLI plus 8-tool MCP workflow on EXE `07BC…` with PASS and
  no blocking defects: products/builds 71586/71619, `zhCN`, environment
  fallback, text/FDID slicing, candidate/metadata/content find semantics, grep
  variants, BLP→PNG via `blp`/`read`/`extract` with PNG structure/CRC/IHDR/
  IDAT-decode-size/filter checks and cross-flow PNG byte hash parity (the
  independent RGBA pixel oracle belongs to Gate 2 above), named `zhCN` Map DB2
  and offline generic `field_N` filters/limits,
  daemon reuse/status/stop/`--no-daemon`, and full MCP workflow with handle
  close and base64 hash cross-check. Minor observations are reflected in README
  (sliced-text LF normalization vs byte-exact raw hashes, unsigned Windows
  binary/FileVersion absence, coarse unavailable-verify error text,
  `skippedFiles` on unreadable wildcard matches, products covering build
  discovery).
- **Dynamic review:** independent validation executed Gates 1–3 on the frozen
  source/EXE. Hosted CI and Linux/macOS runtime remain unexecuted.

### Gate 5 — Docs, license, and CI readiness

**Status:** Passed for accepted baseline commit
`9c907b71df6a934afcd2b6939388a6a43bab8b13` — independent whole-app static
acceptance READY (no remaining concrete P1/P2), independent final G5 12/12, package
verification 11/11, packaged EXE moved-run/PE 7/7, and packaged MCP 19/19.
Hosted CI and Linux/macOS runtime were unexecuted (explicit limit). This
closeout commit changes only `docs/VALIDATION.md` on top of that accepted
baseline; no recursive self-acceptance of the closeout commit is claimed.

**Observed results:**

- **Accepted baseline:** independent static acceptance is bound to repo commit
  `9c907b71df6a934afcd2b6939388a6a43bab8b13`, implemented source
  `7e54e3a84cd9e6268a6bca0fef88665ec42b1dfe` (CODEC `90f7b76`, IPC `f632b275`,
  cache `a5e3f28`); the 251-file baseline was accepted with no remaining
  concrete P1/P2 by the source-readonly static/license review.
- **Interface:** final `--help`, subcommand help, and MCP `tools/list` match the
  documented CLI/MCP contract (8 tools, including `casc_extract`
  `convert: "png"` enum; no CLI/schema change from optimization).
- **Docs/links/privacy (independent G5 12/12):** repo HEAD `9c907b7` clean, `master`
  unchanged at `da54d07`, 251 tracked files, no legacy Node files,
  `node_modules/` and `target/` absent, public private/secret scans 0 findings,
  and 146 relative links resolve. SKILL remains frozen at SHA-256
  `7B4A0ABB…` (matches walkthrough).
- **Licenses/CI:** `LICENSE` is MIT; native notices retain CascLib MIT,
  embedded zlib, SHA-1 BSD election, legacy OpenSSL/SSLeay, Rijndael, MD5,
  lookup3, and separately licensed Microsoft static C/C++ runtime terms.
  Cargo metadata's normal/build graph has 114 crates matching
  `THIRD_PARTY_RUST.md` 114 rows / 114 files (zero missing/extra), plus 13
  Rust 1.100.1 standard-library notice files. CI configures Windows/Linux/macOS
  locked fetch, offline tests/release builds, and notice-bearing artifact
  upload.
- **Final package verification (independent 11/11, baseline `9c907b7`, fixed EXE
  `07BC…`):** package contains 142 files = 141 `SHA256SUMS` entries plus the
  manifest, all hash-matching; 139 packaged documentation and license files
  byte-match the final repo baseline. Packaged EXE moved-run/PE checks passed 7/7 with
  OS-only imports, and the packaged MCP smoke passed 19/19 (8 tools and error
  recovery, exit 0). Package content contains the executable and
  docs/notices/manifest only (no game data, tests, or development dependency
  trees). ZIP/package hashes remain in the external sidecar rather than being
  embedded in tracked docs.
- **Closeout scope:** this commit modifies only `docs/VALIDATION.md`. Source,
  SKILL, notices, and accepted evidence counts are unchanged; the refreshed
  package and its external hash/docs-diff byte check follow separately.

## Pre-optimization historical snapshot (`172cdbf` / `2CDB…`)

The Gate 1–5 material below is the prior `172cdbf` candidate evidence, retained
for history and not reused for changed optimized source.

### Gate 1 — Offline unit and protocol tests

**Status:** Passed for pre-optimization candidate `172cdbf` — independent validation at 61/61 tests

**Commands:**

```sh
cargo fetch --locked   # fetch locked dependencies once
cargo test --workspace --locked --offline
```

**Final combined observed result (`172cdbf`):** Independent validation ran a fresh
snapshot of the final source on Windows x64 with rustc/cargo 1.100.1:
**61 passed, 0 failed, 0 ignored** — root library 8, root main 7, CLI
integration 6, codecs 24, IPC unit 13, IPC transport integration 3; doc-tests
0. The run also recorded workspace clippy with `-D warnings` and
`cargo build --release --locked --offline` both passing. Tests ran offline and
locked without live WoW storage, covering CLI parsing,
listfile/branch/locale/path safety, codecs, daemon lifecycle/IPC, MCP JSON-RPC,
and malformed input. The same offline test is configured in
`.github/workflows/ci.yml`; hosted CI execution is not claimed.

**Historical observed result (`b83965e`):** An earlier run on the same host
recorded 54 passed (root lib 8, main 4, CLI 6, codecs 20, IPC unit 13, IPC
transport 3), 0 failed, 0 ignored. This is retained as historical evidence,
not as the final-freeze result.

### Gate 2 — Live dual-client CASC smoke

**Status:** Passed for pre-optimization candidate `172cdbf` — independent validation 24/24 checks
(Windows release SHA-256 `2CDBB645D26762AEB1EF6A69F41A402DAE39B5816AF673FC3C46D36141C773CC`)

**Commands exercised:** Final release executable against real `wow` build
71586 and `wowf` build 71619 in `enUS` and `zhCN`, using `products`, `info`,
`find`, `find --verify`, `grep`, `read` by path/FileDataID, `verify`, `blp`,
`extract --convert png`, `db2` (named + generic + offline), MCP stdio
initialize/`tools/list`/tool calls, path-safety cases, Unicode path variants,
moved-executable and PE import checks. The run recorded 24 checks, 0 failures.

**Observed results:**

- **Products/builds:** `products` reported `wow` 71586 and `wowf` 71619 with
  `enUS`/`zhCN`; `info` passed for all four product/locale combinations.
- **Search/verification:** `find` returned 20 / total_count 21;
  `find --verify` metadata check marked 15 available and 5 unavailable.
  `grep` found `GetInstanceInfo` in 2 files and `SecretWhen` with 247 hits
  across 22 files.
- **Raw reads/hashes:** BLP read by path and FileDataID (including `wowf`)
  matched SHA-256
  `f030d8d8bf1f250377a6c7128311d3fd9efeffa5be35902bff4c74438e1debad`;
  incomplete `wowf` raw reads were rejected (non-partial semantics).
- **Codecs:** Path/FileDataID/manifest `extract --convert png` produced 3 PNGs
  with exact pixels (RGBA SHA-256 starting `43ea5ad2`) while raw extraction
  remained unchanged; per-entry conversion failures were reported safely.
  Named-DBD `db2` passed 8 combinations / 6,716 real rows with 0 field
  mismatches (including `zhCN` `Map` ID 0 `东部王国` and `MapDifficulty` ID 7
  `需要达到至少11级才能进入。`). Generic offline DB2 with an empty cache
  returned `schemaSource: "generic"`, `schemaAvailable: false`, raw `field_N`,
  1,201 `Map` / 1,940 `MapDifficulty` full rows plus 75 / 142 incomplete
  `wowf` rows with explicit warnings.
- **MCP:** 8 tools listed; handle lifecycle/no-reuse, text/binary truncation,
  malformed-argument `-32602` vs operational `isError` distinction, parse-error
  recovery, and exit status 0 all passed.
- **Safety/portability:** No-overwrite, traversal/root-directory escape,
  junction and hard-linked-leaf `--force` protections preserved external files.
  ASCII vs Unicode storage/listfile/DBD paths produced identical results.
  Moving the executable to an empty directory still worked. PE imports were
  OS-only (`advapi32`, `api-ms-win-core-synch-l1-2-0`, `bcryptprimitives`,
  `kernel32`, `ntdll`, `WS2_32`), with no VCRUNTIME/MSVCP/CascLib/Node DLLs.

### Gate 3 — Matching-query benchmark

**Status:** Pre-optimization benchmark evidence recorded at `172cdbf`; target
misses disclosed below (cold `find`, warm `grep`, warm `db2`)

**Method:** Final Windows release executable (SHA-256
`2CDBB645D26762AEB1EF6A69F41A402DAE39B5816AF673FC3C46D36141C773CC`), 5
repetitions, listfile 156,791,961 bytes (SHA-256
`87DA20F122FC27AF8C305CAEE0610C5FD8A9D91E0CF17B4290E8D3AB5F5B5442`).
"Cold" is a fresh CLI process with `--no-daemon` (OS page cache **warm**, not
OS-cold); "warm" uses the transparent daemon prewarmed once per operation.
Outputs were byte-identical across all operations. Values are median
`[min–max]` milliseconds.

| Metric | Supplied baseline (user-provided; reference only) | v2 cold `--no-daemon` median `[min–max]` | v2 warm-daemon median `[min–max]` | Validation target check |
| --- | ---: | ---: | ---: | --- |
| Open (info) | 2,922 ms | Not separately benchmarked | — | — |
| Find | 12,852 ms | 250.22 ms `[245.97–257.17]` | 16.72 ms `[16.04–17.59]` | cold **MISS** ≤200 ms; warm PASS ≤30 ms |
| Find --verify | — | 2,772.45 ms `[2,751.12–2,850.44]` | 15.11 ms `[14.67–16.90]` | warm PASS ≤30 ms |
| Read | 10.4 ms (Lua, user-supplied) | 2,596.47 ms `[2,571.35–2,719.86]` | 14.56 ms `[13.94–15.19]` | warm PASS ≤30 ms |
| Grep | — | 2,861.61 ms `[2,853.89–2,894.39]` | 168.24 ms `[164.33–173.06]` | warm **MISS** ≤30 ms |
| DB2 | — | 2,617.57 ms `[2,603.66–2,642.12]` | 40.76 ms `[40.00–48.34]` | warm **MISS** ≤30 ms |

**Daemon cache checks (independent validation):** distinct masks/branch omission
returned correct results; listfile modification and same-size replacement
invalidated the retained snapshot (added/removed rows reflected; replaced row
content found); `daemon status` reported not running after `daemon stop`; no
stray daemons remained.

**About the supplied baseline:** these numbers were supplied by the user as a
reference baseline (open 2,922 ms, find 12,852 ms, read 10.4 ms). The supplied
read 10.4 ms is a Lua read, while the v2 rows measure BLP reads; they are not a
same-asset comparison. The repository does not claim their hardware, client
build, corpus size, cache state, or exact commands, and they must not be
presented as v2 measurements or as an independently reproduced A/B comparison.
The validation target thresholds in the last column come from the validation
plan, not from the supplied baseline.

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

The supplied historical baseline (open 2,922 ms, find 12,852 ms, read 10.4 ms
for a Lua read, 149.5 MB listfile) is a separate supplied datapoint. This
warm-page-cache run did not reproduce the 12,852 ms find time; do not present
the two as the same query or cache state.

### Gate 4 — Independent static/dynamic review and SKILL-only fresh-agent simulation

**Status:** Passed for pre-optimization snapshot — independent static/license
acceptance at docs `90adf82` / source `172cdbf`, fresh SKILL-only walkthrough
PASS (no blockers), with runtime behavior independently exercised in Gates 1–3

**Observed results:**

- **Static/license review:** no remaining concrete P1/P2 in reviewed source;
  CORE, IPC, codec, vendor, license, and public-documentation parity checks
  passed (source-readonly review; it executed no builds/tests).
- **Fresh SKILL-only walkthrough:** a fresh agent using only `SKILL.md`
  completed the representative workflow with PASS and no blockers.
- **Dynamic review:** independent validation executed the final binary for Gate 1
  (61/61 tests plus clippy/release), Gate 2 (24/24 live checks), and Gate 3
  (cold/warm benchmark with target misses disclosed above).
- **Limits:** reviewer execution was source-only; hosted CI and Linux/macOS
  runtime were not executed (also stated in Gate 5).

### Gate 5 — Docs, license, and CI readiness

**Status:** Repository evidence complete for pre-optimization snapshot; hosted
CI and Linux/macOS runtime were not executed (explicit limit)

**Observed results:**

- Built binary `--help`, subcommand help, and MCP `tools/list` match the
  documented CLI/MCP contract (8 tools, including `casc_extract`'s
  `convert: "png"` enum).
- Public docs contain portable paths only; private-path, credential, internal
  terminal/ticket, legacy Node-command, and broken-local-link scans returned
  zero findings. No legacy Node entry points or dependency manifests remain
  tracked; `node_modules/` and `target/` are absent from the repository.
- `LICENSE` is MIT. `docs/THIRD_PARTY.md` retains CascLib's MIT grant plus
  embedded zlib, SHA-1 (BSD alternative elected), legacy OpenSSL/SSLeay,
  Rijndael, MD5, and lookup3 notices, and the separately licensed Microsoft
  static C/C++ runtime notice. `docs/THIRD_PARTY_RUST.md` covers the final
  114-crate distributed Cargo graph with retained texts; 13 Rust 1.100.1
  standard-library notice files are retained under `docs/licenses/rust-std/`.
- CI workflow is configured for Windows/Linux/macOS: locked dependency fetch,
  offline Cargo tests, offline release build, and artifact upload including
  the executable, `LICENSE`, `docs/THIRD_PARTY.md`, `docs/THIRD_PARTY_RUST.md`,
  and `docs/licenses/**`. No hosted CI run was executed during validation;
  Linux/macOS runtime was not executed locally.
- Documentation link/path scan and static doc parity review passed for this
  historical snapshot; the later optimized baseline and accepted closeout
  evidence are recorded in the final optimized section above.

## Repository hygiene

**Status:** Verified for accepted baseline commit
`9c907b71df6a934afcd2b6939388a6a43bab8b13` by independent static acceptance and
final validation G5 (12/12); this docs-only closeout adds no source or tracked files.

Recorded at release time:

- accepted baseline `9c907b7` had a clean working tree, 251 tracked files,
  source `7e54e3a` plus documentation evidence, and no generated artifacts,
  legacy Node files, or private files;
- `master` unchanged at `da54d070f917bb035bbe820d28f722e185883576`;
- no push or merge performed as part of local validation;
- this closeout commit changes only `docs/VALIDATION.md`; the refreshed package
  and external hash/docs-diff check follow separately, without embedding a ZIP
  self-reference in tracked docs.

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
| 2026-12-24 | Engine probe mechanism clarification | Later full-size read evidence supersedes the earlier retry description | A single full-size `CascReadFile` returns success with the short local prefix (9,736/9,505 bytes) when the tail is locally unavailable. Public ordinary `read`/`verify` require complete reads and treat such payloads as errors; only DB2 explicitly permits accessible-prefix decoding and maps it to `complete:false` with a warning. |
| 2026-12-24 | Gate 1 — offline unit/protocol tests (historical) | `cargo fetch --locked` once; `cargo test --workspace --locked --offline` at commit `b83965e` (Windows x64, Rust 1.100.1, scratch-scoped target/temp) | **PASS at b83965e**: 54 passed, 0 failed, 0 ignored (root lib 8, main 4, CLI 6, codecs 20, IPC unit 13, IPC transport 3). |
| 2026-12-24 | Final combined candidate freeze | Commit `172cdbf0c4206a51d4b1980741a400fed33fbc3e`; Windows release SHA-256 `2CDBB645D26762AEB1EF6A69F41A402DAE39B5816AF673FC3C46D36141C773CC` | Implementation report recorded 61 workspace tests plus clippy/fmt and generic-DB2/PNG smokes; independent Gates 1–5 were pending at freeze and are superseded by entries below. |
| 2026-12-24 | Gate 1 — offline unit/protocol tests (pre-optimization snapshot) | Independent validation fresh snapshot of `172cdbf`; `cargo test --workspace --locked --offline`; workspace clippy `-D warnings`; `cargo build --release --locked --offline` | **PASS**: 61 passed, 0 failed, 0 ignored (root lib 8, main 7, CLI 6, codecs 24, IPC unit 13, IPC transport 3); clippy and release build passed. |
| 2026-12-24 | Gate 2 — live dual-client CASC smoke (pre-optimization snapshot) | Independent validation 24 CLI/MCP/safety/Unicode/PE checks against final executable and `wow` 71586 / `wowf` 71619 in `enUS`/`zhCN` | **PASS 24/24**: product/locale matrix, find/find--verify, grep 2+247 hits, BLP path/FDID hash, exact PNG RGBA, non-partial wowf rejection, named DB2 6,716 rows/0 mismatch, generic offline DB2 1,201/1,940 + 75/142 warnings, PNG extract 3 exact, raw extract unchanged, MCP 8 tools/errors/truncation, safety and Unicode parity, moved exe, OS-only PE imports. |
| 2026-12-24 | Gate 3 — matching-query benchmark (pre-optimization snapshot) | Independent validation 5 reps; final executable; listfile 156,791,961 bytes SHA-256 `87DA20F1…B5442`; cold `--no-daemon` vs prewarmed daemon; warm OS page cache | Median `[min–max]` ms: find 250.22 `[245.97–257.17]` cold / 16.72 `[16.04–17.59]` warm; find--verify 2,772.45 / 15.11; read 2,596.47 / 14.56; grep 2,861.61 / 168.24; db2 2,617.57 / 40.76. Target misses: cold find ≤200, warm grep ≤30, warm db2 ≤30; passes: warm find/find--verify/read ≤30. Outputs byte-identical; daemon cache/invalidation checks passed. |
| 2026-12-24 | Gate 4 — independent review + SKILL-only walkthrough (pre-optimization snapshot) | Static/license source-readonly acceptance at docs `90adf82` / source `172cdbf`; fresh SKILL-only walkthrough | **PASS**: static no remaining concrete P1/P2 and parity accepted; fresh SKILL-only walkthrough PASS with no blockers; runtime checks covered in Gates 1–3; hosted CI/Linux-macOS runtime not executed. |
| 2026-12-24 | Gate 5 — docs/license/CI readiness (pre-optimization snapshot) | Final docs parity at `90adf82`; 114-crate + 13 Rust 1.100.1 std notice bundle; CI 3-OS workflow; repository scans | Docs/help/tools parity and link/private/Node scans 0 findings; LICENSE/notices/CI artifact packaging present; clean tree, 251 tracked files, master unchanged `da54d07`; hosted CI and Linux/macOS runtime not executed. |
| 2026-12-24 | Optimized candidate freeze | Source commit `7e54e3a84cd9e6268a6bca0fef88665ec42b1dfe`; Windows release SHA-256 `07BC687B4D471FC7F151B419FAC91A58A79EA072BCCFDE3B46BD4CC1E70A4BAD` | Performance source change (bounded raw cache, indexed listfile matches, validated raw JSON forwarding); independent Gate 1–5 rerun and benchmark recorded in rows below. |
| 2026-12-24 | Gate 1 — optimized final | Independent validation at source `7e54e3a` snapshot tree `ff82baa5…`; `cargo test --workspace --locked --offline`; fmt/clippy `-D warnings`/release; targeted regressions 4/4 | **PASS 10/10**: 71 tests passed, 0 failed, 0 ignored (root lib 10, main 8, CLI 6, codecs 25, IPC unit 17, transport 5); rebuilt Gate-1 EXE SHA-256 `bf3a5183…9467` (distinct from delivered `07BC…`). |
| 2026-12-24 | Gate 2 — optimized final | Independent validation on published EXE `07bc687b…a4bad` (7,495,680 bytes) | **PASS 85/85 checks across six suites plus 8 wrapper checks**: core 29, generic DB2 13, extraction safety 10, Unicode 7, MCP 19, moved EXE/PE OS-only 7; details in Gate 2 above. |
| 2026-12-24 | Gate 3 — optimized timed benchmark | 5 repetitions; published EXE `07bc687b…a4bad`; listfile 156,791,961 bytes SHA `87da20f1…b5442`; cold `--no-daemon` vs prewarmed daemon; OS page cache warm; 5 exact queries in Gate 3 above | **PASS all targets**: cold find 123.01 `[120.74–129.42]` ms; warm find 14.80 `[14.61–16.68]`, find --verify 15.42 `[14.74–16.17]`, read 16.51 `[15.48–16.91]`, grep 23.71 `[23.37–25.68]`, db2 25.92 `[25.24–28.80]`; all status 0/stderr empty/output hashes byte-identical. Non-timed daemon/cache/raw-JSON checks 41/41 + 11/11 PASS. |
| 2026-12-24 | Gate 4 — optimized independent review + SKILL walkthrough | Static source `7e54e3a` + CODEC `90f7b76` + IPC `f632b275` + cache `a5e3f28`; fresh SKILL-only walkthrough on EXE `07BC…` | **PASS**: static no remaining concrete P1/P2; fresh SKILL-only walkthrough PASS no blockers on SKILL SHA `7B4A0ABB…`; minor observations documented in README; runtime Gates 1–3 above. |
| 2026-12-24 | Gate 5 — optimized docs/license/CI readiness | Accepted baseline commit `9c907b7`; notices 114 Cargo + 13 Rust 1.100.1 std + native/MSVC; CI 3-OS packaging; repo scans | **PASS for accepted baseline**: docs/help/tools parity and link/private/Node scans 0 findings; clean tree, 251 tracked files, master unchanged `da54d07`; hosted CI and Linux/macOS runtime unexecuted. |
| 2026-12-24 | Independent whole-app static acceptance (baseline `9c907b7`) | Implemented source `7e54e3a`, CODEC `90f7b76`, IPC `f632b275`, cache `a5e3f28`; 251-file accepted baseline | **READY** whole-app static/license acceptance with no remaining concrete P1/P2; reviewer source-readonly, executed no builds/tests. |
| 2026-12-24 | Final G5 and package verification (independent validation, baseline `9c907b7`) | G5 12/12 on clean HEAD `9c907b7`; package verification 11/11; packaged EXE moved-run/PE 7/7; packaged MCP 19/19; 142 package files = 141 `SHA256SUMS` entries + manifest; 139 packaged documentation and license files byte-match baseline | **PASS**; package uses fixed EXE `07BC…`, contains no game data/dev dependency trees/private paths/legacy Node; ZIP hash stays in external sidecar, not in tracked docs. This closeout is docs-only; refreshed package hash/docs-diff check follows externally. |
