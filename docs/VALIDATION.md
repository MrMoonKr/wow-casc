# Validation and Evidence

This file records reproducible evidence for `wow-casc` v2. It is a log of
observed commands, not a marketing summary.

**Current status:** performance rework produced optimized source commit
`7e54e3a84cd9e6268a6bca0fef88665ec42b1dfe` (Windows release SHA-256
`07BC687B4D471FC7F151B419FAC91A58A79EA072BCCFDE3B46BD4CC1E70A4BAD`); its
independent Gate 1–5 evidence and SKILL walkthrough are pending. The detailed
Gate 1–5 sections below are retained as the **pre-optimization snapshot** for
source `172cdbf0c4206a51d4b1980741a400fed33fbc3e` (binary `2CDB…`) and must not
be reused as evidence for changed source. Hosted CI and Linux/macOS runtime
were **not** executed. Only fill a row from a command that actually ran against
the stated build; leave it pending or blocked when evidence is unavailable.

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
| Current optimized candidate (gates pending) | commit `7e54e3a84cd9e6268a6bca0fef88665ec42b1dfe`; Windows release SHA-256 `07BC687B4D471FC7F151B419FAC91A58A79EA072BCCFDE3B46BD4CC1E70A4BAD` |
| Pre-optimization evidence snapshot (sections below) | commit `172cdbf0c4206a51d4b1980741a400fed33fbc3e`; Windows release SHA-256 `2CDBB645D26762AEB1EF6A69F41A402DAE39B5816AF673FC3C46D36141C773CC` |
| Rust/toolchain version | rustc 1.100.1 (`20ddd0171`, 2026-11-25), cargo 1.100.1 |
| OS / architecture | Windows x64 locally; Linux/macOS local runtime unverified, hosted CI not run |
| Storage fixture (`<WoW>/Data`) | Local WoW installation; products `wow` build 71586 and `wowf` build 71619 |
| Client builds (product/branch/locale) | `wow` 71586 / `wowf` 71619, `enUS` and `zhCN`; Gate 2 independent validation PASS (24/24 checks) |
| Listfile source/version | `community-listfile.csv` (156,791,961 bytes; SHA-256 `87DA20F122FC27AF8C305CAEE0610C5FD8A9D91E0CF17B4290E8D3AB5F5B5442`; 2,320,768 non-empty rows); local copy or fixed official download |
| Cache state (cold/warm, offline) | Gate 3 cold (`--no-daemon`) and warm-daemon benchmarks recorded; offline paths covered by tests and Gate 2 |

## Five mission evidence gates

> **Historical snapshot notice:** the Gate 1–5 sections below record the
> pre-optimization candidate `172cdbf` / binary `2CDB…`. Performance rework
> changed source (`7e54e3a` / binary `07BC…`), so those results remain
> historical until fresh independent evidence is appended for the optimized
> candidate.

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
| Read | 10.4 ms | 2,596.47 ms `[2,571.35–2,719.86]` | 14.56 ms `[13.94–15.19]` | warm PASS ≤30 ms |
| Grep | — | 2,861.61 ms `[2,853.89–2,894.39]` | 168.24 ms `[164.33–173.06]` | warm **MISS** ≤30 ms |
| DB2 | — | 2,617.57 ms `[2,603.66–2,642.12]` | 40.76 ms `[40.00–48.34]` | warm **MISS** ≤30 ms |

**Daemon cache checks (independent validation):** distinct masks/branch omission
returned correct results; listfile modification and same-size replacement
invalidated the retained snapshot (added/removed rows reflected; replaced row
content found); `daemon status` reported not running after `daemon stop`; no
stray daemons remained.

**About the supplied baseline:** these three numbers were supplied by the user
as a reference baseline (open 2922 ms, find 12852 ms, read 10.4 ms). The
repository does not claim their hardware, client build, corpus size, cache
state, or exact commands, and they must not be presented as v2 measurements or
as an independently reproduced A/B comparison. The validation target thresholds
in the last column come from the validation plan, not from the supplied
baseline.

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
- Documentation link/path scan and static doc parity review passed. Final
  evidence-only `VALIDATION.md` commit requires the recorded static recheck.

## Repository hygiene

**Status:** Verified for release-candidate state and this evidence-only docs
commit

Recorded at release time:

- working tree clean after atomic commits (`git status --short` empty);
- `master` unchanged at `da54d070f917bb035bbe820d28f722e185883576`;
- feature branch contains the expected diff (251 tracked files at `90adf82`),
  no generated artifacts, legacy Node files, or private files;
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
| 2026-12-24 | Engine probe mechanism clarification | Later full-size read evidence supersedes the earlier retry description | A single full-size `CascReadFile` returns success with the short local prefix (9,736/9,505 bytes) when the tail is locally unavailable. Public ordinary `read`/`verify` require complete reads and treat such payloads as errors; only DB2 explicitly permits accessible-prefix decoding and maps it to `complete:false` with a warning. |
| 2026-12-24 | Gate 1 — offline unit/protocol tests (historical) | `cargo fetch --locked` once; `cargo test --workspace --locked --offline` at commit `b83965e` (Windows x64, Rust 1.100.1, scratch-scoped target/temp) | **PASS at b83965e**: 54 passed, 0 failed, 0 ignored (root lib 8, main 4, CLI 6, codecs 20, IPC unit 13, IPC transport 3). |
| 2026-12-24 | Final combined candidate freeze | Commit `172cdbf0c4206a51d4b1980741a400fed33fbc3e`; Windows release SHA-256 `2CDBB645D26762AEB1EF6A69F41A402DAE39B5816AF673FC3C46D36141C773CC` | Implementation report recorded 61 workspace tests plus clippy/fmt and generic-DB2/PNG smokes; independent Gates 1–5 were pending at freeze and are superseded by entries below. |
| 2026-12-24 | Gate 1 — offline unit/protocol tests (pre-optimization snapshot) | Independent validation fresh snapshot of `172cdbf`; `cargo test --workspace --locked --offline`; workspace clippy `-D warnings`; `cargo build --release --locked --offline` | **PASS**: 61 passed, 0 failed, 0 ignored (root lib 8, main 7, CLI 6, codecs 24, IPC unit 13, IPC transport 3); clippy and release build passed. |
| 2026-12-24 | Gate 2 — live dual-client CASC smoke (pre-optimization snapshot) | Independent validation 24 CLI/MCP/safety/Unicode/PE checks against final executable and `wow` 71586 / `wowf` 71619 in `enUS`/`zhCN` | **PASS 24/24**: product/locale matrix, find/find--verify, grep 2+247 hits, BLP path/FDID hash, exact PNG RGBA, non-partial wowf rejection, named DB2 6,716 rows/0 mismatch, generic offline DB2 1,201/1,940 + 75/142 warnings, PNG extract 3 exact, raw extract unchanged, MCP 8 tools/errors/truncation, safety and Unicode parity, moved exe, OS-only PE imports. |
| 2026-12-24 | Gate 3 — matching-query benchmark (pre-optimization snapshot) | Independent validation 5 reps; final executable; listfile 156,791,961 bytes SHA-256 `87DA20F1…B5442`; cold `--no-daemon` vs prewarmed daemon; warm OS page cache | Median `[min–max]` ms: find 250.22 `[245.97–257.17]` cold / 16.72 `[16.04–17.59]` warm; find--verify 2,772.45 / 15.11; read 2,596.47 / 14.56; grep 2,861.61 / 168.24; db2 2,617.57 / 40.76. Target misses: cold find ≤200, warm grep ≤30, warm db2 ≤30; passes: warm find/find--verify/read ≤30. Outputs byte-identical; daemon cache/invalidation checks passed. |
| 2026-12-24 | Gate 4 — independent review + SKILL-only walkthrough (pre-optimization snapshot) | Static/license source-readonly acceptance at docs `90adf82` / source `172cdbf`; fresh SKILL-only walkthrough | **PASS**: static no remaining concrete P1/P2 and parity accepted; fresh SKILL-only walkthrough PASS with no blockers; runtime checks covered in Gates 1–3; hosted CI/Linux-macOS runtime not executed. |
| 2026-12-24 | Gate 5 — docs/license/CI readiness (pre-optimization snapshot) | Final docs parity at `90adf82`; 114-crate + 13 Rust 1.100.1 std notice bundle; CI 3-OS workflow; repository scans | Docs/help/tools parity and link/private/Node scans 0 findings; LICENSE/notices/CI artifact packaging present; clean tree, 251 tracked files, master unchanged `da54d07`; hosted CI and Linux/macOS runtime not executed. |
| 2026-12-24 | Optimized candidate freeze | Source commit `7e54e3a84cd9e6268a6bca0fef88665ec42b1dfe`; Windows release SHA-256 `07BC687B4D471FC7F151B419FAC91A58A79EA072BCCFDE3B46BD4CC1E70A4BAD` | Performance source change (bounded raw cache, indexed listfile matches, validated raw JSON forwarding); independent Gate 1–5 rerun, benchmark, and fresh SKILL walkthrough pending. Developer samples are not recorded as gate results. |
