# Architecture

> **Draft status:** This document describes the intended v2 architecture and the
> boundaries that are already fixed by the public contract. Engine-internals
> sections marked **Pending evidence** must be completed from the verified
> engine spike and the built binary before release.

## Overview

`wow-casc` v2 is a single Rust binary that exposes two front ends over one CASC
engine:

- a command-line interface (CLI) for shells, scripts, and agents;
- a built-in stdio Model Context Protocol (MCP) server for MCP clients.

The binary does not require Node.js and does not ship a separate MCP server
script. Both front ends call the same engine and codec code, so opening,
listing, searching, reading, verifying, and extracting use one implementation.
The CLI and MCP do not invoke each other.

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
                              (<WoW>/Data)             (offline-capable)      (short-lived)
```

## Process model

- **CLI process.** A CLI invocation validates arguments, resolves the selected
  storage/product/branch/locale, performs the requested operation, and writes
  either human-readable text or JSON. Binary file bytes are written directly
  to a file path rather than printed as base64.
- **Built-in MCP server.** The same binary speaks MCP over standard input and
  standard output. MCP handles are session-scoped, expire after 10 minutes of
  inactivity, and can be closed explicitly with `casc_close`.
- **Daemon.** By default, CLI calls may use a local daemon to keep CASC storage
  metadata warm between short-lived commands. The daemon exits after 5 minutes
  without requests. `--no-daemon` bypasses it for a single invocation; the
  daemon-management commands report status and stop a running daemon.
  **Pending evidence:** finalize exact command names, per-user scoping, IPC
  transport, and lock behavior from the implemented binary help.
- **Cache.** Listfile, DBD definitions, and derived codec results can be cached.
  Normal operation may refresh network-backed inputs when allowed; offline mode
  forbids network access and relies only on cached or explicitly supplied
  inputs. Cache paths must be portable and may be overridden by the public CLI
  cache option. **Pending evidence:** record final cache layout, invalidation,
  and cache-management commands.

## Engine

The engine owns CASC storage opening, product/install discovery, active
build metadata (`codeName`, `buildNumber`, product, branch, locale), path and
FileDataID lookup, verified availability checks, byte-range reads, and file
extraction. Path and FileDataID lookups feed the same typed file handle so that
`read`, `verify`, `extract`, `find --verify`/only-available, `grep`, and slicing
agree on whether a file is present in the active build.

**Engine spike: Pending evidence.** The following must be recorded from the
core worker's verified spike, not inferred from the legacy Node implementation:

- engine/library selected and why;
- CASC client/build combinations used for the dual-client smoke;
- products, branches (including `forever`/`wowf`), locales, and FileDataID
  behavior observed in those clients;
- index/open cost, memory behavior, and read-path behavior;
- known CASC limitations, failure modes, and unsupported formats;
- whether any third-party source is vendored and the resulting notice needed
  in `docs/THIRD_PARTY.md`.

Until that evidence is recorded, no engine-choice claim is release evidence.

## Product, branch, and locale selection

A WoW `Data` directory can contain metadata for multiple products and branches.
The CLI and MCP resolve the active product and branch before path search/read
operations so that results and `buildNumber` provenance describe one client
build. Selection aliases (such as the legacy retail/mainline naming and the
`forever`/`wowf` branch pairing) are normalized by one shared resolver.
Locale selection follows the same explicit-resolution path and is reported in
metadata when it affects lookup.

`buildNumber` is part of every evidence record: Blizzard can move, replace, or
remove CASC resources between builds, so a path or hash without its build is
incomplete provenance.

## Search and verification

The listfile is an index of names collected across products and versions, not
proof that the active build contains a file. Therefore:

1. A listfile lookup yields **candidates** (`available`/size may be null).
2. Branch/product/locale filters narrow candidates conservatively.
3. Lazy loading keeps the listfile out of commands that do not need names.
4. `verify`/`--only-available` checks readability against the active CASC
   storage and reports the result for returned candidates only.
5. An exact `read` is the strongest verification of content and provenance.

`grep` applies to text content and reports path, build, and match locations;
it must not turn listfile candidates into claimed-readable files without
checking the storage. Large binary data is never emitted as base64 by the CLI.

## Extraction and safety

Extraction accepts explicit paths/FileDataIDs or a manifest, preserves
CASC-relative directory structure, and rejects absolute paths, `..`, drive or
stream qualifiers, and other output-directory escapes. Existing outputs are
protected unless overwrite is explicitly requested. Links/junctions that could
redirect an output outside the chosen directory are rejected. All requested
files are reported, and any failure produces a nonzero exit code.

## Built-in MCP compatibility

The MCP adapter preserves the legacy four tools and their core semantics:

| Tool | Inputs | Core behavior |
| --- | --- | --- |
| `casc_open` | `storagePath` | Opens CASC storage and returns a handle plus build/install metadata. |
| `casc_find` | `handleId`, `mask`, optional listfile, branch/flavor aliases, `maxResults`, `verify` | Finds candidates (default 200, max 1000), with pagination and candidate/verification metadata. |
| `casc_read` | `handleId`, `filePath` | Returns UTF-8 text or base64 binary. Legacy bounds remain 100 KiB text and 500 KiB binary with truncation metadata. |
| `casc_close` | `handleId` | Closes the handle; repeated close reports `closed: false`. |

Handles expire after 10 minutes of inactivity and release the underlying CASC
session. Additive fields are allowed in compatible responses; new v2
capabilities such as FileDataID reads, codecs, and daemon management are
documented from the built binary's actual MCP tool list and CLI help.

## Codecs

- **BLP to PNG:** decodes a CASC BLP texture into a PNG output file.
- **DB2 to JSON:** exports DB2 rows to JSON, optionally using a DBD schema for
  named fields.
- **DBD:** loads DBD definitions from an explicit file or the offline cache.

Raw `read`/`extract` remain byte-exact; codecs are separate derived operations
with their own outputs and cache entries. **Pending evidence:** final codec
options, supported BLP/DB2 variants, DBD lookup order, and error behavior from
the codec worker's verified runs.

## Platform and build model

Release builds are produced for supported Windows, Linux, and macOS targets
from the Cargo project. Offline unit tests exercise parsing, filtering, path
safety, protocol conversion, codecs, and cache logic without a WoW install;
live dual-client smoke tests are separate evidence. The public CI workflow
fetches locked dependencies, runs Cargo unit tests with `--offline`, and builds
release binaries; CI does not claim live-client coverage it did not run.

## References

- [README](../README.md) — public CLI and MCP usage.
- [DECISIONS](DECISIONS.md) — rationale and trade-offs.
- [VALIDATION](VALIDATION.md) — recorded command evidence and benchmark table.
- [THIRD_PARTY](THIRD_PARTY.md) — third-party notices.
