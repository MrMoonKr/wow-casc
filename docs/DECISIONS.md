# Decisions

This file records the significant architecture and product decisions behind
`wow-casc` v2. Each record states the context, the decision, alternatives that
were considered, and the consequences. Records marked **Pending evidence** are
intentionally not closed until the engine spike or a recorded validation run
supports them.

## D1: Ship one Rust binary with both CLI and built-in stdio MCP

- **Status:** Accepted
- **Date:** 2026-12-24

### Context

v1 shipped a Node.js CLI, an Agent Skill, and a separate MCP entry point backed
by a shared JavaScript core. That required a Node runtime and dependency tree,
and kept native storage work in a Node binding. v2 needs lower startup and
lookup overhead, direct binary file output, and one distributable artifact.

### Decision

Build `wow-casc` v2 as a single Rust binary. It provides the CLI and a built-in
stdio MCP server over one shared engine and codec implementation.

### Alternatives considered

- **Keep the Node implementation and optimize it.** Rejected: leaves the
  runtime/prerequisite burden and does not address the requested single-binary
  deployment model.
- **Ship separate CLI and MCP binaries.** Rejected: two artifacts can drift in
  engine behavior, versioning, and packaging.
- **Keep a long-running HTTP MCP server.** Rejected for the default interface:
  stdio is compatible with existing MCP hosts and needs no listening port.

### Consequences

- Windows, Linux, and macOS releases can distribute one executable per target.
- CLI and MCP compatibility can be tested against the same core.
- Vendor notices must cover the binary's dependencies.

## D2: Preserve the compatible `casc_open`, `casc_find`, `casc_read`, and `casc_close` contract

- **Status:** Accepted
- **Date:** 2026-12-24

### Context

Existing MCP callers depend on the four v1 tools, their input names, handle
semantics, candidate-versus-readable distinction, and response shape. v2 also
needs new capabilities.

### Decision

Keep the four MCP tool names and their required inputs compatible:
`casc_open(storagePath)`, `casc_find(handleId, mask, ...)`,
`casc_read(handleId, filePath)`, and `casc_close(handleId)`. Preserve handle
TTL behavior (10 minutes of inactivity), idempotent close reporting, candidate
semantics by default, `verify` behavior, and legacy text/binary truncation
bounds (100 KiB text, 500 KiB binary) in MCP responses. Additive response fields
are allowed.

### Alternatives considered

- **Replace the tool names with a new v2 API.** Rejected: breaks existing MCP
  clients without a migration benefit.
- **Make `casc_find` verify every result by default.** Rejected: changes cost
  and semantics for callers that only need listfile candidates.

### Consequences

- Protocol tests must pin the tool names, required fields, and core response
  behavior.
- New CLI features do not require breaking the existing four MCP tools.

## D3: Use official CascLib after the native `cascette-rs` layout mismatch

- **Status:** Accepted; full build/test proof pending
- **Date:** 2026-12-24

### Context

The engine must open a local WoW `Data` root, resolve products and branches
(including `forever`/`wowf`), handle locale-scoped resources, resolve paths and
FileDataIDs, prove readability for `verify`/`--only-available`, support slicing
and extraction, and work for at least two client products. The legacy Node
path used a CascLib binding, but v2 needs a Rust single-binary engine and must
establish what actually opens native Blizzard storage layouts.

### Decision

A spike compiled `casc-storage` 0.4.3 (`cascette-rs`) with `rustc`/`cargo`
1.100.1 and tested native `Data/wow` and `Data/wowf` roots (each with
131072-byte `.idx` files). Passing the product roots directly returned
`OPEN_OK` but all-zero `indices`/`archives`/`files`/`bytes`, because the
library expected `data`/`indices` children. A follow-up fixture arranged
`indices` to the product root and `data` to `Data/data`; it loaded 16 indices
and 1,917,997 `wow` entries / 16 indices and 1,662,386 `wowf` entries, but
real `ekey`/`ckey` lookups returned `Entry not found` for both roots and
parsed keys were malformed. That lookup failure rejects `casc-storage` 0.4.3
for these native WoW roots; it is not a blanket claim about other layouts.

Use the official Ladislav Zezula CascLib (pinned commit
`52f2edcfad3bf8ba5d88154ae6a1b79348fbe779`), built via its MSVC/CMake toolchain
and statically linked, as the CASC backend. Keep the integration scoped
narrowly to the storage operations `wow-casc` needs. Before release, record
build proof, final platform support, dual-client results, and complete vendor
notices in [THIRD_PARTY](THIRD_PARTY.md).

### Alternatives considered

- **Use `casc-storage` 0.4.3 (cascette-rs) as the native backend.** Rejected:
  with the arranged fixture it loaded indices but failed known key lookups and
  produced malformed parsed keys, so it could not reliably read the clients.
- **Keep the Node CascLib binding.** Rejected: violates the single-binary Rust
  goal and reintroduces the Node runtime.
- **Use another pure-Rust CASC implementation without lookup proof.** Rejected:
  `OPEN_OK` and non-zero index counts alone are not sufficient evidence;
  compatibility must be proved by resolving real keys and reading files.

### Consequences

- Release builds require a working C API/FFI integration and platform build
  support for the statically linked native library.
- CascLib source vendored into the repository requires complete third-party
  notices in [THIRD_PARTY](THIRD_PARTY.md), including embedded component
  grants.
- End-to-end `wow`/`wowf`/Classic smoke results remain required evidence; the
  spike alone is not a passing storage gate.

## D4: Keep a short-lived daemon by default, with an explicit opt-out

- **Status:** Accepted
- **Date:** 2026-12-24

### Context

Short CLI invocations repeatedly pay CASC index/open cost if each process opens
the storage from scratch. A persistent worker can keep metadata warm, but an
unbounded background process is undesirable for isolation and cleanup.

### Decision

Use a current-user local daemon over a user-scoped IPC endpoint (Windows named
pipe or Unix domain socket) that exits after 5 minutes without requests.
Provide `--no-daemon` for callers that bypass it, plus `daemon status` and
`daemon stop` so users can inspect and terminate it explicitly. The daemon
retains one parsed listfile as an immutable bounded in-memory snapshot keyed by
file identity/freshness, reusing it across distinct queries and invalidating it
when the file changes. IPC frames, requests, and startup are bounded; peer
identity/permissions and stale endpoint recovery are checked before serving.
Default CLI behavior uses the daemon when beneficial. The MCP server runs its
own stdio session with handle-scoped storage and a 10-minute handle TTL; it
does not use the CLI daemon.

### Alternatives considered

- **Always start cold per CLI call.** Rejected as the only mode because startup
  and listfile/index work would repeat for every command.
- **Run a daemon with no idle shutdown.** Rejected: leaves resident processes
  and file handles behind after use.
- **Use an unauthenticated localhost TCP port.** Rejected: any local principal
  could query or stop the daemon and precreate the endpoint.
- **Require the daemon for every operation.** Rejected: breaks single-command
  portability and makes failures harder to isolate; `--no-daemon` remains a
  first-class path.

### Consequences

- Daemon lifecycle needs concurrency, stale-process, disconnect-isolation, and
  stop/status tests.
- Idle shutdown is part of the public behavior, not an implementation detail.
- Unix runtime hardening is source/tests-reviewed where Unix hosts are
  unavailable; hosted/local runtime execution status is recorded in
  [VALIDATION](VALIDATION.md).

## D5: Treat listfile matches as candidates and make availability checks explicit

- **Status:** Accepted
- **Date:** 2026-12-24

### Context

The community listfile contains names accumulated across many products and
versions. A name in the listfile does not prove that the active client build
can open the file. Loading the listfile for commands that do not search names
also wastes time.

### Decision

Load the listfile lazily, only when a path-name lookup needs it. Return
listfile matches as candidates by default. Branch/product/locale filters narrow
candidates conservatively. Keep the availability checks distinct:

- CLI `find --verify`/`--only-available` perform a metadata open/size check
  without content decompression and label verification `metadata`.
- Standalone `verify` performs a content read and reports `readable`.
- MCP `casc_find` with `verify: true` performs content-read verification with
  legacy readable/unreadable labels.

An exact read remains the strongest content/provenance check. Support an
explicit listfile override, a local/cached community listfile (auto-fetched and
cached when missing in normal online mode), and offline use of the cache.

### Alternatives considered

- **Return only files openable in the current build by default.** Rejected:
  hides cross-version candidates and changes the compatible `casc_find`
  semantics.
- **Treat CLI metadata verification as content readability.** Rejected: opening
  metadata does not prove payload bytes are locally readable, especially for
  incomplete `wowf` files.
- **Download or parse the listfile eagerly on every open.** Rejected: adds
  latency and network dependence to commands that do not need it.

### Consequences

- Find/verify output must state the verification method and distinguish
  metadata availability from content reads.
- Offline behavior depends on cache validity and explicit listfile input; first
  use with a missing listfile incurs network download work.

## D6: Include product, branch, locale, and FileDataID selection in the public CLI model

- **Status:** Accepted
- **Date:** 2026-12-24

### Context

A `Data` directory is shared by multiple products/branches and localized
resources, and some assets are addressed by FileDataID rather than a path.
Evidence without the selected product, branch, locale, and build can be
ambiguous.

### Decision

Expose explicit product and branch selection, including the `forever`/`wowf`
branch pairing and legacy branch aliases, plus locale selection. Support
FileDataID lookup alongside path lookup for read, verify, and extract. Include
the active build metadata in responses.

### Alternatives considered

- **Infer one branch globally and omit selectors.** Rejected: ambiguous with
  multiple installed clients and hides provenance.
- **Support FileDataID only through the listfile.** Rejected: some IDs have no
  known name; direct ID lookup is required.

### Consequences

- Resolver behavior and branch aliases need unit coverage.
- Evidence records should include product/branch/locale/build.

## D7: Keep raw reads byte-exact and make codecs separate operations

- **Status:** Accepted
- **Date:** 2026-12-24

### Context

Users need both exact CASC bytes (for hashes and compatibility) and convenient
decoded forms for textures and database tables.

### Decision

`read` and `extract` write original bytes unchanged by default. Explicit codec
operations provide derived outputs: `blp`/`read --convert png` and
`extract --convert png` (suffix-preserving `.png` naming, derived hashes,
per-entry failures) decode BLP2 direct paletted/BGRA/DXT1/DXT3/DXT5 textures
to PNG; `db2` decodes WDC4/WDC5
tables to JSON with optional named DBD schemas, exact `Field=Value` filters
(ANDed), and a row limit. Named DBD schemas yield typed/named localized fields
and are required for sparse records; when a schema is unavailable, normal
tables fall back to bounded generic raw `field_N` columns with explicit
`schemaSource`/`schemaAvailable`/`fieldStorage` metadata and a warning, with no
semantic type guessing. Unsupported BLP/DB2 variants and sparse records without
a schema fail rather than producing guessed output. When a local DB2 is
incomplete (for example some `wowf` tables), expose `complete: false` and a
warning and return only accessible records; never recover keys or bypass
inaccessible sections.

### Alternatives considered

- **Auto-decode binary formats during read.** Rejected: loses byte fidelity and
  surprises callers expecting the CASC payload.
- **Fail all DB2 decoding when no DBD is available.** Rejected: blocks offline
  inspection of normal tables; a bounded untyped fallback with explicit labels
  is more useful and does not pretend semantic typing.
- **Guess semantic types for generic columns.** Rejected: incorrect for
  localized/string/float encodings; generic output stays raw and explicit.
- **Shell out to external converters.** Rejected: breaks the single-binary
  offline model.

### Consequences

- Codec correctness, malformed-input bounds, and unsupported-format errors need
  dedicated validation.
- Incomplete local payloads must be reported honestly; partial decodes are not
  evidence of complete data or key recovery.
- Generic output is explicitly untyped and separate from named-DBD acceptance;
  sparse generic input is rejected until a schema is supplied.

## D8: Make cache and offline behavior explicit

- **Status:** Accepted
- **Date:** 2026-12-24

### Context

Listfile downloads, DBD definitions, and derived codec outputs can be reused,
but network access may be unavailable or unwanted. Stale or partial downloads
must not silently corrupt a working cache.

### Decision

Support offline operation (`--offline`) that performs no network requests and
uses only explicit inputs or bounded cached data. Listfile auto-download happens
only in normal online mode when no explicit/local listfile exists; explicit
nonexistent `--listfile` paths error. DBD schemas use a bounded cache selected
by `--dbd-cache-dir`. Downloads are streamed/validated before replacing a
usable cache, and failed refreshes keep an older usable entry. There is no
standalone cache command; cache location is controlled by public inputs and
`--dbd-cache-dir`.

### Alternatives considered

- **Always require a fresh network fetch.** Rejected: unusable offline and
  slower for repeat calls.
- **Write untrusted partial downloads directly over the cache.** Rejected:
  corrupts a working offline baseline.
- **Expose a separate cache-clearing CLI.** Rejected: unnecessary surface for
  v2; users can manage the documented cache directory and offline inputs.
- **Cache incomplete raw prefixes or bypass fresh `read`/`verify`.** Rejected:
  partial data would be mistaken for complete content; ordinary reads and
  verification stay uncached. Only complete assets enter the bounded
  `grep`/`db2` LRU (32 MiB / 1,024 entries globally), keyed to the held storage
  context. Freshness follows CLI/daemon root/product/locale/`.build.info`
  generation; MCP handles retain a snapshot until reopened. In-place changes
  without a build-info update require daemon stop/reopen or handle reopen, a
  documented freshness limit.

### Consequences

- Cache state is part of error reporting and testing.
- Validation must include offline failure/success and refresh-failure fallback;
  benchmark runs using an existing listfile must not be conflated with
  first-use download cost.
- Tests must cover complete-only admission, caller-limit rechecks, snapshot
  reuse/freshness invalidation, and stale-snapshot behavior after in-place
  mutation without build-info changes.

## D9: Validate with recorded command evidence and label the supplied baseline

- **Status:** Accepted
- **Date:** 2026-12-24

### Context

Performance and compatibility claims are easy to overstate, especially when
comparing a new Rust binary with a baseline supplied by a user rather than a
uniformly re-run measurement. Passing checks must be traceable to commands.

### Decision

Record validation commands and observed outcomes in
[VALIDATION](VALIDATION.md). Label the user-provided baseline
(open 2922 ms, find 12852 ms, read 10.4 ms) as **supplied baseline**, not as a
v2 measurement or a controlled A/B result. Do not mark a gate passing until its
command has actually run against the stated build/environment. Keep the five
evidence gates, repository hygiene, and independent review status explicit.

### Alternatives considered

- **Copy performance numbers into marketing prose.** Rejected: mixes supplied
  targets with measured results.
- **Report only pass/fail without commands.** Rejected: cannot be reproduced or
  audited.

### Consequences

- Documentation edits must follow measured evidence.
- Unrun or unavailable checks remain visibly pending or blocked, not passing.

## D10: CI runs offline Cargo tests and release builds on Windows, Linux, and macOS

- **Status:** Accepted
- **Date:** 2026-12-24

### Context

The repository must demonstrate that the Rust project builds consistently on
supported desktop platforms and that unit tests do not depend on a live WoW
installation. Offline tests verify that test execution does not silently fetch
new crates.

### Decision

Use a GitHub Actions matrix for Windows, Linux, and macOS. In each job, fetch
the locked dependencies once, then run Cargo unit tests with `--offline` and
build release binaries with `--offline`. Live client smoke tests and benchmark
measurements remain separately recorded evidence, not CI claims.

### Alternatives considered

- **Test only on Linux.** Rejected: release targets include Windows and macOS,
  and path/symlink behavior differs across them.
- **Allow tests to fetch dependencies while running.** Rejected: cannot
  distinguish a reproducible offline test environment from an accidental fetch.

### Consequences

- `Cargo.lock` and dependency availability are required for CI.
- Matrix failures block release readiness; live smoke must still be reported
  honestly when unavailable in CI.
