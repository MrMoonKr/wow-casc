# Architecture

`wow-casc` v2 is a single Rust binary with two public front ends over one CASC
engine and codec implementation:

- a command-line interface (CLI) for shells, scripts, and agents;
- a built-in stdio Model Context Protocol (MCP) server for MCP clients.

The binary does not require Node.js and does not ship a separate MCP server
script. Both front ends share the same storage, listfile, codec, and output
safety code. The CLI and MCP do not invoke each other.

> **Evidence status:** architecture and CLI/MCP behavior are described from the
> implementation and release-candidate interface. Passing/failing release gates
> are tracked only in [VALIDATION](VALIDATION.md); this document does not claim
> that pending gates have passed.

```text
                 +------------------------------+
  shell/scripts ->|          wow-casc CLI        |--+
                 +------------------------------+  |
                                                   v
                 +------------------------------+  +-----------------------+
  MCP client --->| built-in stdio MCP transport |->|    shared Rust core   |
                 +------------------------------+  |  CASC + index + codecs|
                                                   +-----------+-----------+
                                                               |
                                    +--------------------------+---------------------+
                                    |                          |                     |
                              CASC storage             cache / listfile       daemon worker
                              (<WoW>/Data)             (offline-capable)      (per-user IPC)
```

## Process model

- **CLI process.** A CLI invocation validates arguments, resolves storage,
  product, branch, and locale, sends an operation request, and prints raw text
  (for `read` without `--json`) or JSON. Relative input/output paths are
  resolved against the caller's current directory before an operation is
  dispatched. Binary file bytes are written to disk; they are not printed as
  base64 by the CLI.
- **Built-in MCP server.** `wow-casc mcp` speaks line-delimited JSON-RPC over
  standard input/output. MCP handles are session-scoped, expire after 10
  minutes of inactivity, and can be closed with `casc_close`. Malformed
  requests/tool failures return protocol or tool errors without requiring a
  restart.
- **Daemon.** By default CASC operations use a current-user local daemon that
  keeps storage metadata warm between short-lived CLI invocations. It retains
  one parsed listfile as an immutable bounded anonymous-memory snapshot keyed
  by file identity/freshness, reuses it across distinct queries, and
  invalidates it when the source listfile changes (response caching is
  additional). The IPC endpoint is derived from the current OS user and
  namespace (Windows named pipe or Unix domain socket) with bounded frames,
  request/startup deadlines, peer checks, and stale-endpoint recovery. The
  daemon exits after 300 seconds (5 minutes) without requests. `--no-daemon`
  runs one invocation in-process; `daemon status` and `daemon stop` inspect or
  stop it. `products` and `mcp` do not use the CLI daemon.
- **Cache.** Name lookups use an explicit `--listfile`, a local
  `community-listfile.csv` beside the storage root/current directory, or the
  cached community listfile in normal online mode; `--offline` forbids network
  fetches. DB2 DBD schemas use a bounded cache selected by `--dbd-cache-dir`,
  with offline mode preventing network refreshes. `grep`/`db2` may reuse a
  bounded in-memory cache of complete raw assets (LRU, 32 MiB / 1,024 entries
  globally) keyed to the held storage context; caller limits are rechecked and
  incomplete/negative prefixes are not cached. Ordinary `read`/`verify` remain
  uncached. CLI freshness follows canonical root/product/locale and
  `.build.info` generation/mtime; MCP handles retain their snapshot until
  closed/reopened, so in-place mutations without a build-info change require a
  daemon stop/reopen or handle reopen. No standalone cache command is exposed.

## Engine

The engine owns CASC storage opening, product/install discovery, active build
metadata (`codeName`, `buildNumber`, product, branch, locale), path and
FileDataID lookup, availability checks, partial local reads that retain
completeness status, safe extraction, and codec inputs. Path and FileDataID lookups feed the same
storage abstraction so `read`, `verify`, `extract`, `find`, `grep`, and `db2`
agree on the active build and local availability.

### Verified engine spike (2026-12-24)

The Rust spike compiled `casc-storage` 0.4.3 (`cascette-rs`) with
`rustc`/`cargo` 1.100.1 and tested native WoW product roots `Data/wow` and
`Data/wowf` (each containing 131072-byte `.idx` files). Passing those product
roots directly to `CascStorage::new` + `load_indices` returned `OPEN_OK` but
zero `indices`/`archives`/`files`/`bytes`, because the library expected
`data`/`indices` children rather than the product root layout.

A follow-up fixture arranged those children (`indices` pointing at the product
root, `data` at the shared `Data/data`). With that arrangement, `wow` loaded
16 indices and 1,917,997 entries and `wowf` loaded 16 indices and 1,662,386
entries, but real encoded-key (`ekey`/`ckey`) reads returned `Entry not found`
for both roots and parsed keys were malformed. This rejects `casc-storage`
0.4.3 for the observed native WoW roots on lookup evidence, not as a blanket
claim about other layouts.

**Spike conclusion:** do not use `cascette-rs` as the native backend for
`wow`/`wowf`. The selected backend is the official Ladislav Zezula CascLib
(pinned upstream commit
`52f2edcfad3bf8ba5d88154ae6a1b79348fbe779`) built and statically linked through
its CMake build. The vendor tree is kept to the storage operations `wow-casc`
needs and is recorded in [THIRD_PARTY](THIRD_PARTY.md).

CascLib-backed probes have read complete `wow` build 71586 DB2 payloads in
`enUS` (FileDataID 1349477, 133,219 bytes) and `zhCN` (130,211 bytes), and
9,736-byte `enUS` / 9,505-byte `zhCN` WDC5 prefixes for `wowf` build 71619.
The native full-size read call can report success with those short local
prefixes when the tail is locally unavailable. Public ordinary `read`/`verify`
require complete non-partial reads and therefore treat such incomplete payloads
as errors; only DB2 uses the explicitly allowed accessible-prefix mode and
reports `complete: false` with a warning. Locale selection was exercised with
masks for `enUS` (2) and `zhCN` (64). This is engine/probe evidence; full
application gates remain tracked in [VALIDATION](VALIDATION.md).

## Product, branch, and locale selection

A WoW `Data` directory can contain metadata for multiple products and branches.
`products` reads `.build.info` beside the data root and reports product,
version, build number, and locales. CLI/MCP requests resolve one product,
branch, and locale before lookup so results and `buildNumber` provenance
describe one client build.

Branch aliases normalize to canonical values (`mainline`, `ptr`, `classic`,
`vanilla`, `tbc`, `wrath`, `cata`, `mists`, `forever`); `forever`, `wowf`, and
`camelot` normalize to `forever`. When `--product` is omitted it is inferred
from the branch (`forever` → `wowf`, `ptr` → `wowt`, `vanilla` →
`wow_classic_era`, other Classic branches → `wow_classic`, otherwise `wow`).
Locale lookup is explicit and rejects unknown values rather than falling back
silently.

`buildNumber` is part of every evidence record: Blizzard can move, replace, or
remove CASC resources between builds, so a path or hash without its build is
incomplete provenance.

## Search and verification

The listfile is an index of names collected across products and versions, not
proof that the active build contains a file. `wow-casc` therefore separates
three levels:

1. **Listfile candidate.** `find` returns matching names by default. A listfile
   match alone does not prove readability.
2. **CLI metadata check.** `find --verify` and `find --only-available` open
   metadata and obtain size without content decompression; responses label
   verification `metadata`. `--only-available` keeps entries passing that
   metadata check.
3. **Content read.** Standalone `verify` reads content and reports
   `verification: "readable"` only on success. MCP `casc_find` with
   `verify: true` also performs content-read verification (reporting legacy
   readable/unreadable labels and `verification.method: "content"`). An exact
   `read` is the strongest content evidence.

Listfile loading is lazy (only name-based operations need it); `grep` scans
readable text content, skips binaries, and bounds match/context output. None of
these paths recovers encryption keys or bypasses locally unavailable sections.

## Extraction and safety

Extraction accepts explicit paths/FileDataIDs or a manifest and defaults to
raw byte-exact output, preserving CASC-relative directory structure
(FileDataIDs use `fdid/<id>`). With `--convert png`, each item is decoded as
BLP2 to PNG, its validated output suffix becomes `.png` while preserving
directories (`fdid/<id>.png` for FileDataIDs), derived size/hash are reported,
and an unconvertible entry fails individually without aborting other entries.
Extraction rejects absolute paths, `..`, drive or stream qualifiers, and other
output-directory escapes. Existing outputs are protected unless `--force` is
supplied. Output operations reject links/junctions (and non-regular existing
targets) that could redirect or block writes; daemon and standalone execution
share the same safety checks. All requested files are reported, and any failure
produces a nonzero exit code.

## Built-in MCP compatibility

The MCP adapter preserves the four legacy tools and adds four v2 tools over the
same storage handle:

| Tool | Inputs | Core behavior |
| --- | --- | --- |
| `casc_open` | `storagePath` | Opens CASC storage; optional `product`/`locale`; returns handle, build/install metadata, TTL, hints. |
| `casc_find` | `handleId`, `mask`, optional listfile, branch/flavor aliases, `maxResults`, `verify` | Finds candidates (default 200, max 1000). With `verify: true`, performs content-read verification with readable/unreadable metadata. |
| `casc_read` | `handleId`, `filePath` | Returns UTF-8 text or base64 binary. Legacy bounds remain 100 KiB text and 500 KiB binary with truncation metadata. |
| `casc_close` | `handleId` | Closes the handle; repeated close/expired handle reports `closed: false`. |
| `casc_info` | `handleId` | Returns handle storage/build metadata. |
| `casc_grep` | `handleId`, `pattern` | Text search with optional mask, listfile, context, maxMatches, caseSensitive, literal. |
| `casc_db2` | `handleId` | Decodes DB2 with optional path/fdid/table/listfile/dbd cache/limit/filter/offline. |
| `casc_extract` | `handleId`, `outputDir` | Extracts optional paths/fdids with listfile/force and optional `convert: "png"` using shared naming/safety rules. |

Handles expire after 10 minutes of inactivity and release the underlying CASC
session. `casc_read` retains the legacy base64 response and truncation behavior
for compatibility; the CLI is the full-binary output path. Additive fields and
tools remain compatible with v1 callers.

## Codecs

- **BLP to PNG:** `blp` (and `read --convert png`) decodes BLP2 direct
  paletted/BGRA/DXT1/DXT3/DXT5 textures to PNG files. Unsupported variants fail
  rather than emitting guessed pixels.
- **DB2 to JSON:** `db2` decodes WDC4/WDC5 tables with optional named DBD
  schemas, exact `Field=Value` filters (repeated predicates ANDed), row limits,
  and explicit offline/cache controls. A named DBD yields typed/named fields
  (`schemaSource: "dbd"`, `schemaAvailable: true`) and is required for
  localized semantics and sparse records. When a schema is unavailable (no
  table/DBD, offline cache miss, failed fetch), normal tables fall back to
  bounded generic decoding with raw `field_N` columns, `schemaSource:
  "generic"`, `schemaAvailable: false`, `fieldStorage` metadata, and a warning
  without semantic type guessing; sparse generic records fail explicitly.
- **Incomplete local files:** DB2 reads stop at inaccessible sections and
  return `complete: false` plus a warning with only accessible records; schema
  warnings are independent of completeness. No key recovery or cryptographic
  bypass is implemented.

Raw `read`/`extract` remain byte-exact by default; explicit conversions
(`read --convert png`, `blp`, `extract --convert png`, and `db2`) are derived
operations with their own outputs and bounded offline-capable caches.

## Platform and build model

The workspace builds `wow-casc` with the statically linked CascLib engine via
CMake/MSVC on Windows and target-specific CMake wiring on Unix. Offline unit and
protocol tests exercise parsing, filtering, path safety, output races, codecs,
IPC/daemon lifecycle, and MCP JSON-RPC without a live WoW install. The CI
workflow fetches locked dependencies, runs Cargo tests with `--offline`, builds
release binaries on Windows, Linux, and macOS, and uploads each binary with its
license/notice files. Hosted CI and Unix runtime execution are recorded only
if actually run; local Unix runtime may remain unverified on a Windows host.

## References

- [README](../README.md) — public CLI and MCP usage.
- [DECISIONS](DECISIONS.md) — rationale and trade-offs.
- [VALIDATION](VALIDATION.md) — recorded command evidence and benchmark table.
- [THIRD_PARTY](THIRD_PARTY.md) — third-party notices.
