---
name: wow-casc
description: Read, search, verify, extract, and decode files from a local World of Warcraft CASC installation using the single-binary wow-casc CLI or its built-in stdio MCP server. Use for Blizzard UI source, BLP textures, DB2/DBD data, FileDataIDs, CASC paths, product/branch/locale selection, or current client build verification. Do not use for ordinary files under the live AddOns directory.
---

# Use wow-casc

Invoke the `wow-casc` executable from `PATH` (or the repository-relative
release build such as `target/release/wow-casc`; `.exe` on Windows). Do not
hard-code a machine-specific absolute path and do not use the retired Node
entry points.

A storage path is the WoW **`Data` root**, for example `<WoW>/Data` (on Windows
`<WoW>\Data`). Do not pass `_retail_\Data`, `_retail_`, or the live `AddOns`
directory.

## Workflow

1. **Identify the client context** when the installation has multiple products
   or branches: run `wow-casc products --storage '<WoW>/Data' --json`, then pass
   `--product`, `--branch`, and `--locale` as needed. Branch aliases include
   `retail`/`mainline`, `ptr`, `classic`, `vanilla`, `tbc`, `wrath`, `cata`,
   `mists`, and `forever`/`wowf`/`camelot` (normalized to `forever`). When
   `--product` is omitted it is inferred from the branch (`forever` → `wowf`,
   `ptr` → `wowt`, `vanilla` → `wow_classic_era`, other Classic branches →
   `wow_classic`, otherwise `wow`). Contradictory explicit product/branch pairs
   are rejected; choose a consistent pair.
2. **Prefer an exact read** when the CASC path or FileDataID is known:
   `wow-casc read --storage '<WoW>/Data' --path '<casc-path>' --json` or
   `--fdid <id>`. Record `buildNumber`, product, branch, locale, and hash with
   any artifact used as evidence.
3. **Write binary output directly to a file.** Use `--output <file>` for BLP,
   PNG, DB2, audio, or other binary data; never request base64 in model
   context. Existing files require `--force` before overwrite. For long text
   files, slice lines with `--start-line` and `--end-line` (1-based, inclusive)
   instead of dumping the whole file.
4. **Use `find` only when the path is unknown.** Listfile loading is lazy.
   Specify a likely `--branch` and a small `--max-results` (default 200, max
   1000). Treat every match as a **candidate**; a listfile match alone does not
   prove the active build can open it.
   - CLI `find --verify` and `--only-available` perform a metadata open/size
     check only (no content decompression); reports label verification as
     `metadata`.
   - `wow-casc verify --path <casc-path>` (or `--fdid <id>`) performs a content
     read and reports `readable` only when that read succeeds.
   - MCP `casc_find` with `verify: true` performs content-read verification and
     reports readable/unreadable counts; default MCP results remain candidates.
   - An exact successful `read` is the strongest content evidence.
5. **Use `grep` for text search** over readable files:
   `wow-casc grep --storage '<WoW>/Data' --pattern '<regex>' --mask '<wildcard>'
   --max-matches <n> [--context <lines>] [--case-sensitive] [--literal] --json`.
   Matching is case-insensitive regex by default; `--literal` escapes regex
   syntax. Use a narrow mask and bounded match count. Binary content is skipped.
6. **Use `verify` for an exact readability check**, separate from `find
   --verify`: `wow-casc verify --storage '<WoW>/Data' --path '<casc-path>'
   --json` (or `--fdid <id>`). It performs a non-partial content read and exits
   nonzero when a local file is incomplete (for example some `wowf` payloads);
   treat that as a failed read, not a partial success. Only `db2` uses an
   accessible-prefix decoding mode with `complete: false`/warning. `wow-casc`
   does not recover encryption keys or bypass unavailable sections.
7. **Use `extract` for batches** instead of dozens of single-file reads:
   `--path <casc-path>` and/or `--fdid <id>` repeated, or `--manifest
   <paths.txt>`, with `--output-dir <dir>` and optional `--force`. Manifest
   blank lines and `#` comments are ignored. Default extraction preserves raw
   bytes and CASC-relative paths; FileDataID extractions are written under
   `fdid/<id>`. With `--convert png`, each item is decoded as BLP2 to PNG, its
   validated suffix becomes `.png` while preserving directories (FileDataIDs
   `fdid/<id>.png`), and derived size/hash are reported per entry; an
   unconvertible item fails only that entry. Paths are confined to the output
   directory; never try to escape it. All entries are reported, and any failure
   yields a nonzero exit code.
8. **Decode derived formats explicitly.** Raw `read`/`extract` remain
   byte-exact:
   - **BLP → PNG:** `wow-casc blp --storage '<WoW>/Data' --path '<file.blp>'
     --output '<file.png>' [--force] --json` (or `--fdid <id>`), or
     `read --convert png --output <file.png>`. Supported inputs are BLP2 direct
     paletted/BGRA/DXT1/DXT3/DXT5; unsupported variants fail rather than
     producing guessed pixels.
   - **DB2 → JSON:** `wow-casc db2 --storage '<WoW>/Data' --path
     '<DBFilesClient/Table.db2>' [--table <Table>] [--limit <n>] [--filter
     'Field=Value'] [--dbd-cache-dir <dir>] [--offline] --json` (or `--fdid
     <id>`). `--table` is inferred from a `.db2` filename or known
     FileDataIDs when possible. A named DBD schema gives typed/named fields
     (`schemaSource: "dbd"`, `schemaAvailable: true`) and is preferred for
     localized semantics (for example Chinese `Map` names). When no DBD is
     available/fetched (including `--offline` cache miss), normal WDC4/WDC5
     tables fall back to generic raw `field_N` columns with `schemaSource:
     "generic"`, `schemaAvailable: false`, `fieldStorage`, and a warning; no
     semantic type is guessed. Sparse records require a DBD and fail
     explicitly without one. `--filter` predicates are repeated, combined with
     AND, and match fields exactly; `--limit` caps returned rows after decode
     validation. Only WDC4/WDC5 are supported; DBD cache files are bounded to
     8 MiB. If a local DB2 is incomplete, output carries `complete: false`, a
     warning, and only accessible records—never describe that as complete and
     never imply key recovery/bypass.
9. **Respect offline and cache state.** `--offline` forbids network access
   (including listfile and DBD schema downloads) and uses explicit inputs or
   the local/per-user cache. Without `--listfile`, the CLI checks a local
   `community-listfile.csv`, then the per-user cache, then (only online)
   downloads the fixed official community listfile; an existing cache is reused
   without periodic refresh. An explicit `--listfile` that does not exist is an
   error. There is no standalone `cache` command; use `--dbd-cache-dir` for DBD
   cache location and `--offline` to prevent downloads. A missing required
   schema or offline listfile fails cleanly.
10. **Use the daemon deliberately.** The default local daemon keeps CASC
    metadata warm between CLI calls, retains one bounded immutable parsed
    listfile snapshot across distinct queries keyed by file identity/freshness
    (invalidated when the listfile changes), and exits after 5 minutes idle.
    `grep`/`db2` may also reuse a bounded cache (32 MiB / 1,024 complete assets)
    tied to the held storage context; ordinary `read`/`verify` stay uncached.
    CLI freshness follows `.build.info` generation/mtime; an MCP handle keeps
    its snapshot until closed/reopened. If assets are modified in place without
    a `.build.info` change, stop/reopen the daemon or MCP handle (or use
    `--no-daemon`) before trusting cached `grep`/`db2` output. `--no-daemon`
    bypasses the daemon for one invocation; `wow-casc daemon status` and
    `wow-casc daemon stop` inspect or stop it. The MCP server runs in its own
    stdio process, not through the CLI daemon.
11. **Use MCP only when the host has no Shell** and exposes the built-in stdio
    MCP server (`wow-casc mcp`). It preserves `casc_open`, `casc_find`,
    `casc_read`, and `casc_close`, and adds `casc_info`, `casc_grep`,
    `casc_db2`, and `casc_extract` (whose optional `convert: "png"` matches CLI
    PNG extraction). Close every handle with `casc_close` when done (handles
    expire after 10 minutes idle). `casc_read` returns text or base64 binary
    with legacy truncation bounds (100 KiB text, 500 KiB binary); use the CLI
    for full binary files.
12. **Do not install dependencies automatically.** If the binary is missing,
    ask the user to provide or build it. Keep private paths, credentials, and
    private workspace references out of outputs and documentation. Report
    `buildNumber`, product, branch, locale, FileDataID/path, and SHA-256 with
    evidence; distinguish metadata checks from full content reads.

See [README.md](README.md) for complete command parameters, MCP tool schemas,
codec limits, daemon/offline behavior, and testing instructions. Validation
evidence belongs in [docs/VALIDATION.md](docs/VALIDATION.md).
