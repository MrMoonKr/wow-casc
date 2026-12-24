# wow-casc

`wow-casc` reads, searches, verifies, extracts, and decodes files from a local
World of Warcraft CASC installation. Version 2 is a single Rust binary that
provides both a command-line interface and a built-in stdio MCP server over one
shared CASC and codec implementation. It does not require Node.js.

Validation status, recorded commands, and the benchmark table live in
[docs/VALIDATION.md](docs/VALIDATION.md); no gate is marked passing there until
its evidence is recorded.

## Quick start

A storage argument is the WoW **`Data` root**, such as `<WoW>/Data` (on Windows,
`<WoW>\Data`). Do not pass `_retail_\Data`, `_retail_`, or the live `AddOns`
directory.

```sh
# List products, builds, and locales found in the installation
wow-casc products --storage '<WoW>/Data' --json

# Show active build metadata for a product/locale
wow-casc info --storage '<WoW>/Data' --product wow --locale enUS --json

# Find candidates, keeping only paths that pass the CLI metadata availability check
wow-casc find --storage '<WoW>/Data' \
  --mask 'interface/addons/blizzard_framexml/mainline/*.lua' \
  --branch retail --only-available --max-results 20 --json

# Read a known text path
wow-casc read --storage '<WoW>/Data' \
  --path 'interface/addons/blizzard_framexml/mainline/alertframes.lua' --json

# Read a file by FileDataID into a raw output file
wow-casc read --storage '<WoW>/Data' --fdid <fdid> --output './asset.blp' --json

# Decode a BLP2 texture to PNG
wow-casc blp --storage '<WoW>/Data' --fdid <fdid> --output './texture.png' --json

# Extract a batch from a manifest
wow-casc extract --storage '<WoW>/Data' \
  --manifest './paths.txt' --output-dir './extracted' --json
```

Always quote storage paths in shells. Results that carry provenance should be
recorded with `buildNumber`, product, branch, locale, and path/FileDataID.

The root [`SKILL.md`](SKILL.md) is the Agent Skill for tool-using assistants.

## Installation

Release artifacts provide one executable for supported Windows, Linux, and
macOS targets. Put it on `PATH` as `wow-casc` (`.exe` on Windows).

Building from source requires, in addition to Rust/Cargo:

- CMake and a C/C++ toolchain (on Windows, the current build uses the
  Visual Studio 17 2022 x64 generator);
- the CascLib source already vendored under `vendor/CascLib/` in this
  repository (no separate CascLib download is needed).

Build:

```sh
cargo fetch --locked
cargo build --release --locked --offline
```

The binary is written to `target/release/wow-casc` (`.exe` on Windows). Use
`--offline` after dependencies are fetched. Live CASC commands require a local
World of Warcraft installation; unit tests do not. The Windows release
candidate is unsigned and may lack Windows FileVersion resources; use
`wow-casc --version` (reports `wow-casc 2.0.0`).

Release artifacts and CI uploads ship the executable with `LICENSE`,
`docs/THIRD_PARTY.md`, `docs/THIRD_PARTY_RUST.md`, and the retained
`docs/licenses/**` texts (including Rust standard-library notices under
`docs/licenses/rust-std/`). Keep those files with the binary when
redistributing. Windows builds use the project-local static C/C++ runtime
(`/MT`); the Microsoft runtime and toolchain remain separately licensed as
described in [docs/THIRD_PARTY.md](docs/THIRD_PARTY.md).

## Concepts

### Products, branches, and locales

`products` reads the installation metadata (`.build.info` beside `Data`) and
reports each product's version, build number, and locales. Multiple products or
builds can be present in one installation.

- `--product` selects the CASC product root (for example `wow` or `wowf`).
  When omitted, it is inferred from the branch: `forever` → `wowf`, `ptr` →
  `wowt`, `vanilla` → `wow_classic_era`, other Classic branches →
  `wow_classic`, otherwise `wow`. Supply `--product` explicitly when the
  installation uses a different product code.
- `--branch` selects listfile/branch filtering. Accepted aliases are normalized
  before use:
  - `retail`, `mainline`, `live`, `wow` → `mainline`
  - `ptr`, `retail_ptr`, `wowt`, `beta` → `ptr`
  - `classic`, `wow_classic` → `classic`
  - `vanilla`, `era`, `classic_era`, `classicera`, `wow_classic_era` →
    `vanilla`
  - `tbc`, `bc`, `bcc`, `burning_crusade` → `tbc`
  - `wrath`, `wotlk` → `wrath`
  - `cata`, `cataclysm` → `cata`
  - `mists`, `mop` → `mists`
  - `forever`, `wowf`, `camelot` → `forever`
- `--locale` selects localized resource resolution (for example `enUS` or
  `zhCN`); `enUS` is the default when omitted. Unknown locale values are
  rejected rather than silently mapped.

Contradictory explicit product/branch selections (for example, `--product wow
--branch forever`) are rejected before storage is opened. Use `products` and
select a consistent product/branch pair; an explicit `--product` that matches
the inferred product is allowed.

### Paths and FileDataIDs

Files can be addressed by CASC path (`--path`) or numeric FileDataID (`--fdid`).
Both resolve through the active product/branch/locale and report build
metadata. If a path read fails, the CLI may consult the listfile to recover its
FileDataID and retry by ID; use exact paths for evidence rather than wildcard
strings.

### Candidates versus readable files

The community listfile contains names collected across products and versions. A
listfile match is only a **candidate**; it does not prove that the active client
build contains or can read the file. `wow-casc` keeps the checks distinct:

- `find` returns listfile candidates by default.
- CLI `find --verify` and `find --only-available` perform a **metadata**
  open/size check (no content decompression) and label verification `metadata`.
  `--only-available` returns only entries that pass that metadata check.
- Standalone `verify --path <casc-path>` or `verify --fdid <id>` performs a
  content read and reports `verification: "readable"` only when the read
  succeeds.
- MCP `casc_find` with `verify: true` performs content-read verification and
  reports readable/unreadable counts (keeping legacy labels), while default MCP
  results remain candidates.
- An exact successful `read` is the strongest content evidence.

None of these modes recovers encryption keys or bypasses sections that are not
locally accessible.

### `buildNumber` provenance

Blizzard can move, replace, or remove CASC resources between builds. Record
`buildNumber` (and product, branch, locale, and path/FileDataID where relevant)
with every source or artifact used as evidence.

## CLI reference

### Global options

Global options may appear before or after the subcommand.

| Option | Description |
| --- | --- |
| `--storage <path>` | WoW `Data` root to open; also readable from `WOW_CASC_STORAGE`. |
| `--product <name>` | Select a CASC product root when inference is not desired. |
| `--branch <name>` | Normalize and apply a branch filter, including `forever`/`wowf`. |
| `--locale <code>` | Select locale (default `enUS`). |
| `--no-daemon` | Run this invocation in-process instead of using the daemon. |
| `--offline` | Forbid network access; use explicit inputs or cache only. |
| `--json` | Emit JSON metadata where a command otherwise prints raw text. |
| `--help`, `--version` | Show help or `wow-casc 2.0.0`. |

### Command summary

| Command | Purpose |
| --- | --- |
| `products` | List products, versions, build numbers, and locales from installation metadata. |
| `info` | Show active product/build/storage metadata. |
| `find` | Lazy listfile wildcard search with branches, metadata verify, and only-available filtering. |
| `read` | Read text, write raw bytes by path/FileDataID, slice text lines, or convert BLP to PNG. |
| `verify` | Check an exact path or FileDataID with a content read. |
| `blp` | Decode a BLP2 texture to a PNG file (BLP2 direct formats only). |
| `extract` | Safely write paths/FileDataIDs in batch while preserving relative layout. |
| `grep` | Search text in readable files with regex/literal matching and context. |
| `db2` | Decode a WDC4/WDC5 DB2 table to JSON using a named DBD schema. |
| `daemon status`, `daemon stop` | Inspect or stop the local daemon (5-minute idle timeout). |
| `mcp` | Run the built-in stdio MCP server. |

### `products` and `info`

```sh
wow-casc products --storage '<WoW>/Data' --json
wow-casc info --storage '<WoW>/Data' --product wow --branch mainline --locale enUS --json
```

`products` returns `storagePath` and a `products` array of
`{product, version, buildNumber, locales}`. `info` returns `codeName`,
`buildNumber`, `localFileCount`, `storagePath`, `product`, and `locale`.

### `find`

```sh
wow-casc find --storage '<WoW>/Data' \
  --mask 'interface/addons/blizzard_framexml/mainline/*.lua' \
  --branch retail --verify --max-results 20 --json
```

Options:

| Option | Description |
| --- | --- |
| `--mask <wildcard>` | Required case-insensitive wildcard: `*` any characters, `?` one character. |
| `--listfile <file>` | Use a specific listfile instead of the local default/download. |
| `--max-results <n>` | Return at most `n` results; default 200, allowed 1–1000. |
| `--verify` | Annotate returned candidates with CLI metadata open/size results. |
| `--only-available` | Keep only candidates passing the CLI metadata check. |

Listfile loading is lazy and only happens for name-based operations. Output
includes `buildNumber`, returned/candidate counts, pagination, listfile
metadata, `method: "mmap-memchr-rayon"`, verification metadata, and `files`
entries (`name`, `path`, `fileDataId`, `size`, `available`, `_source`,
`verification`).

### `read`

```sh
wow-casc read --storage '<WoW>/Data' --path '<casc-path>' --json
wow-casc read --storage '<WoW>/Data' --fdid <id> --output './asset.blp' --json
wow-casc read --storage '<WoW>/Data' --path '<casc-path>' \
  --start-line 10 --end-line 30 --json
wow-casc read --storage '<WoW>/Data' --path '<texture.blp>' \
  --convert png --output './texture.png' --json
```

- `--path` and `--fdid` are mutually exclusive; one is required.
- Text output is printed raw only for `read` without `--json`; add `--json` for
  `{buildNumber, path, fileDataId, size, encoding: "utf8", sha256, text}`.
- Binary data requires `--output` and is written as original bytes; use
  `--force` to replace an existing file.
- `--start-line <n>` / `--end-line <n>` slice 1-based text lines inclusively.
  Sliced JSON text normalizes line endings to LF; the full `sha256` field,
  `--output`, and raw extraction remain byte-exact. MCP `casc_read` preserves
  the original full text line endings.
- `--convert png` decodes BLP2 content to PNG bytes before writing, changing
  the reported `size` and `sha256` to the PNG output.
- `--listfile` allows path-to-FileDataID fallback when a direct path read fails.

### `verify`

```sh
wow-casc verify --storage '<WoW>/Data' --path '<casc-path>' --json
wow-casc verify --storage '<WoW>/Data' --fdid <id> --json
```

`verify` performs a non-partial content read and returns `buildNumber`,
path/FileDataID, `available`, `verification: "readable"`, and `size`, or exits
nonzero when the content cannot be fully read. A locally incomplete file (such
as some `wowf` payloads) is a read failure for ordinary `read`/`verify`, not a
successful short read. Only `db2` uses an accessible-prefix decoding mode and
reports `complete: false` with a warning. Unreadable paths/FileDataIDs fail
with a nonzero exit; the current error text may be generic (`CascLib operation
failed: CascOpenFile failed`) without repeating the path. `verify` never
recovers keys or bypasses unavailable sections.

### `blp`

```sh
wow-casc blp --storage '<WoW>/Data' \
  --path 'interface/tooltips/chatbubble.blp' \
  --output './chatbubble.png' --json
```

`blp` is a convenience form of `read --convert png` and requires `--output`.
It decodes BLP2 direct paletted/BGRA/DXT1/DXT3/DXT5 inputs; unsupported
variants fail instead of emitting guessed pixels. Raw `read`/`extract` remain
byte-exact.

### `extract`

```sh
wow-casc extract --storage '<WoW>/Data' \
  --path '<casc-path>' --path '<casc-path>' \
  --output-dir '<dir>' [--force] --json

wow-casc extract --storage '<WoW>/Data' \
  --manifest '<paths.txt>' --output-dir '<dir>' [--force] --json

wow-casc extract --storage '<WoW>/Data' \
  --fdid <fdid> --output-dir '<dir>' --convert png --json
```

Use repeated `--path` and/or `--fdid`, or `--manifest` with one path per line.
Blank lines and lines beginning with `#` are ignored. By default raw bytes are
extracted unchanged; CASC-relative paths are preserved and FileDataID
extractions are placed under `fdid/<id>`. With `--convert png`, each item is
decoded as BLP2 to PNG, its validated output suffix is changed to `.png`
(preserving directories; FileDataIDs use `fdid/<id>.png`), and per-entry
metadata reports the derived `size` and `sha256`; an unconvertible item fails
only that entry while others may still extract. Absolute paths, `..`,
drive/stream qualifiers, and other output-directory escapes are rejected;
links/junctions that could redirect output outside the directory are rejected.
Existing outputs require `--force`. Every requested entry is reported, and any
failure produces a nonzero exit code.

### `grep`

```sh
wow-casc grep --storage '<WoW>/Data' \
  --pattern 'GetInstanceInfo' \
  --mask 'interface/addons/blizzard_framexml/mainline/*.lua' \
  --max-matches 50 --context 1 --json
```

- `--pattern <regex>` is required; matching is case-insensitive regex by default.
- `--mask` defaults to `*`; narrow it to control scan cost.
- `--literal` treats the pattern as literal text; `--case-sensitive` enables
  case-sensitive matching.
- `--context <n>` includes 0–50 surrounding lines (default 0); `--max-matches
  <n>` (default 200, max 10000; `--max-results` is accepted as an alias) bounds
  matches.
- Files larger than 16 MiB are skipped (`skippedFiles`). Files with more than
  100,000 lines, matches/context lines over 64 KiB, or aggregate match/context
  output beyond the 4 MiB budget stop with `truncated: true` rather than
  emitting oversized/partial rows. Output is
  `{buildNumber, count, matches: [...], truncated, skippedFiles}` with each
  match containing `path`, `line`, `text`, `context`, and `buildNumber`.
- Binary files (NUL in the first 512 bytes) are skipped; unreadable/missing
  files reached through a wildcard mask are skipped and counted in
  `skippedFiles`.

### `db2`

```sh
wow-casc db2 --storage '<WoW>/Data' \
  --path 'DBFilesClient/Map.db2' --table Map --locale zhCN \
  --limit 5 --filter 'ID=0' --json

wow-casc db2 --storage '<WoW>/Data' \
  --fdid 1349477 --table Map --offline \
  --dbd-cache-dir './dbd-cache' --json
```

- `--path` or `--fdid` selects the DB2 payload; `--table` optionally names the
  DBD schema. The table name is inferred from a `.db2` filename stem or known
  FileDataIDs when possible; an unknown FileDataID with no `--table` uses the
  generic path and labels `data.table` as `FDID_<id>`.
- When a named DBD schema is available, fields use its typed/named definitions
  and localized values (for example Chinese `Map` names); output labels
  `schemaSource: "dbd"` and `schemaAvailable: true`. Localized semantics
  require this named DBD path.
- For normal WDC4/WDC5 tables, a missing table, missing/failed DBD fetch, or
  `--offline` cache miss falls back to generic bounded decoding: raw
  `field_N` columns with `schemaSource: "generic"`, `schemaAvailable: false`,
  `fieldStorage` metadata, and a warning; it does not guess semantic types.
  Sparse records without a DBD cannot be located safely and fail explicitly
  instead of guessing.
- `--filter 'Field=Value'` may be repeated; predicates are ANDed and match
  fields exactly. `--limit <n>` caps returned rows; the decoder still validates
  the input before applying the output limit.
- Only WDC4/WDC5 are supported. `--dbd-cache-dir <dir>` selects the bounded
  schema cache (DBD files up to 8 MiB); `--listfile <file>` can recover a
  path's FileDataID. Decoding is bounded to 256 MiB input and a 64 MiB
  decoded-string/key budget.
- `--offline` forbids network schema download and uses cache/explicit inputs or
  the generic fallback.
- Output includes `buildNumber`, `product`, `locale`, `complete`, optional
  `warning`, and decoded `data`. When a locally stored DB2 is incomplete (for
  example some `wowf` tables), `complete` is `false`, accessible records are
  returned, and a warning is emitted. Schema-fallback and incomplete-section
  warnings are independent. The CLI never recovers encryption keys or claims
  inaccessible sections were decoded.

### Daemon, `status`, and `stop`

```sh
wow-casc daemon status --json
wow-casc daemon stop --json
wow-casc info --no-daemon --storage '<WoW>/Data' --json
```

By default CLI operations use a current-user local daemon that keeps storage
metadata warm between calls. It retains one parsed listfile as an immutable
bounded in-memory snapshot keyed by file identity/freshness, reuses it across
distinct queries, and invalidates it when the listfile changes (response
caching is additional). The daemon exits after **5 minutes idle**.
`--no-daemon` runs one invocation in-process. `daemon status` reports
`{running, uptimeSeconds}`; `daemon stop` requests shutdown and reports
`{stopped}`. The IPC endpoint is user-scoped (Windows named pipe or Unix domain
socket) with bounded framing and request/startup deadlines. `mcp` runs its own
stdio session and does not use the CLI daemon.

### Listfile cache and offline mode

- If `--listfile` is supplied, it is used directly; a nonexistent explicit path
  is an error.
- Without `--listfile`, resolution checks a local `community-listfile.csv`
  beside the storage root or in the current directory, then the per-user cache
  (`$LOCALAPPDATA/wow-casc/community-listfile.csv` on Windows;
  `$XDG_CACHE_HOME/wow-casc/community-listfile.csv` or
  `~/.cache/wow-casc/community-listfile.csv` on Unix). If none exists, normal
  online mode downloads the fixed official community listfile and caches it.
  An existing cache is reused without periodic refresh. `--offline` forbids all
  network access and fails cleanly when no local/cached listfile is available.
  First-use listfile download cost is network work and is separate from
  benchmark runs that use an existing 149.53 MiB local listfile.
- Listfile parsing is bounded to a 1 GiB input, 8,000,000 rows, and 4096-byte
  CASC paths; scans count all matches while delivering bounded result batches.
- DBD schemas use `--dbd-cache-dir` and bounded cache reads; `--offline`
  prevents network refreshes. There is no standalone `cache` command.
- Listfile resolution happens before daemon dispatch; cached downloads are
  validated and never silently replace a usable file with a partial result.

### Complete-asset cache and freshness

`grep` and `db2` may reuse a bounded in-memory cache of complete raw assets
(LRU, up to 32 MiB / 1,024 entries globally) keyed to the held storage context;
caller output limits are rechecked on hits, and incomplete/negative prefixes
are never cached. Ordinary `read`/`verify` remain uncached so exact reads and
verification do not rely on this cache.

CLI/daemon freshness follows the canonical storage root, product, locale, and
`.build.info` generation/mtime. An MCP handle keeps its storage snapshot until
it is closed and reopened. If files are modified in place without a
`.build.info` update, stop the daemon or reopen the MCP handle (or use
`--no-daemon`) before relying on cached `grep`/`db2` output.

## Built-in stdio MCP server

Start the built-in MCP server from the same binary:

```sh
wow-casc mcp
```

Example stdio MCP configuration:

```json
{
  "mcpServers": {
    "wow-casc": {
      "type": "stdio",
      "command": "wow-casc",
      "args": ["mcp"]
    }
  }
}
```

The server reports name `wow-casc`, version `2.0.0`, and MCP protocol version
`2024-11-05`; messages are line-delimited JSON-RPC over stdio. Input lines are
bounded to 1 MiB and queued with backpressure. Notifications (no `id`) produce
no response. Invalid requests/params (including unknown tools or invalid
arguments) return JSON-RPC `-32600`/`-32602` errors; operational tool failures
use an MCP tool result with `isError: true`. Handles are session-scoped, expire
after 10 minutes of inactivity, and release their storage on expiry or
`casc_close`.

### Tools

The four v1 tools remain compatible; v2 adds four more tools over the same
storage handle:

| Tool | Required inputs | Behavior |
| --- | --- | --- |
| `casc_open` | `storagePath` | Open storage; optional `product`/`locale`; returns `handleId`, build/install metadata, `ttlMinutes: 10`, and hints. |
| `casc_find` | `handleId`, `mask` | Find candidates with optional `listfilePath`, `maxResults` (default 200, max 1000), branch/flavor aliases (`branch`, `environment`, `flavor`, `productFlavor`, `clientFlavor`), and `verify`. With `verify: true`, performed as a content read and reported with `verification.method: "content"` and readable/unreadable counts. |
| `casc_read` | `handleId`, `filePath` | Return UTF-8 text (no NUL bytes in first 512 bytes) or base64 binary. Text responses over 100 KiB and binary responses over 500 KiB are truncated with `truncated`, `fullSize`, and a hint. |
| `casc_close` | `handleId` | Close a handle; repeated close or an expired handle reports `closed: false`. |
| `casc_info` | `handleId` | Return build/product/locale/storage metadata for a handle. |
| `casc_grep` | `handleId`, `pattern` | Text search with optional `mask`, `listfilePath`, `context`, `maxMatches`, `caseSensitive`, and `literal`. |
| `casc_db2` | `handleId` | Decode DB2 with optional `path`, `fdid`, `table`, `listfilePath`, `dbdCacheDir`, `limit`, `filter`, and `offline`; uses the same named-DBD or generic fallback labels as the CLI. |
| `casc_extract` | `handleId`, `outputDir` | Extract optional `paths`/`fdids` with `listfilePath`, `force`, and `convert` (`"png"`) using the same safe naming/output rules as the CLI. |

MCP `casc_read` keeps the legacy base64 response mode and truncation bounds for
protocol compatibility; use the CLI for full binary files. A listfile match in
`casc_find` is still a candidate unless `verify: true` or an exact `casc_read`
proves readability. Additive fields and tools are compatible with v1 callers.

## Version 2 notes

- Version 2 is a single-binary release; legacy scripts, manifests, and runtime
  dependency trees are not part of the v2 repository.
- The four MCP tools `casc_open`, `casc_find`, `casc_read`, and `casc_close`
  remain compatible, including handle TTL, idempotent close, candidate
  semantics, and MCP read truncation bounds. Version 2 adds `casc_info`,
  `casc_grep`, `casc_db2`, and `casc_extract`.
- `info` can report `localFileCount: 0` on modern builds where that native
  count is unavailable; use `products` for installation metadata and do not
  treat `localFileCount: 0` alone as absence of local data.

## Safety and limits

- Binary data is written by the CLI to files; never inject base64 blobs into
  model context.
- Extraction paths are confined to the chosen output directory; overwrite
  protection is on by default.
- MCP retains the legacy base64 response and truncation behavior; use the CLI
  for full binary output.
- `wowf`/other local DB2 payloads may be incomplete or have inaccessible
  sections. DB2 outputs carry `complete: false` plus a warning with accessible
  records; ordinary `read`/`verify` fail when complete bytes are unavailable.
  `wow-casc` does not perform key recovery or decryption bypasses.
- Keep private paths and credentials out of shared logs and documentation.

## Development and tests

```sh
cargo fetch --locked
cargo test --workspace --locked --offline
cargo build --release --locked --offline
```

Offline unit/protocol tests do not require a WoW installation. Live
dual-client smoke tests, benchmarks, and review status are recorded in
[docs/VALIDATION.md](docs/VALIDATION.md). CI runs the offline Cargo tests and
release builds on Windows, Linux, and macOS; local Linux/macOS runtime may be
unverified if those hosts are unavailable. See
[docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) and
[docs/DECISIONS.md](docs/DECISIONS.md) for design and rationale.

## License

MIT. See [LICENSE](LICENSE). Third-party notices, including vendored CascLib
and its embedded components plus the Rust dependency inventory, are recorded
in [docs/THIRD_PARTY.md](docs/THIRD_PARTY.md) and
[docs/THIRD_PARTY_RUST.md](docs/THIRD_PARTY_RUST.md).
