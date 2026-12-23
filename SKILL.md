---
name: wow-casc
description: Read, search, verify, extract, and decode files from a local World of Warcraft CASC installation using the single-binary wow-casc CLI or its built-in stdio MCP server. Use for Blizzard UI source, BLP textures, DB2/DBD data, FileDataIDs, CASC paths, branch/product/locale selection, or current client build verification. Do not use for ordinary files under the live AddOns directory.
---

# Use wow-casc

Invoke the `wow-casc` executable from `PATH` (or the repository-relative
release build such as `target/release/wow-casc`; `.exe` on Windows). Do not
hard-code a machine-specific absolute path and do not use the retired Node
entry points.

A storage path is the WoW **`Data` root**, for example `<WoW>/Data` (on Windows
`<WoW>\Data`). Do not pass `_retail_\Data` or the live `AddOns` directory.

> **Pre-release note:** command spellings are reconciled against the built
> binary's `--help` before release.

## Workflow

1. **Identify the client context** when the installation has multiple products
   or branches: run `wow-casc products --storage '<WoW>/Data' --json`, then set
   `--product`, `--branch`, and `--locale`. Legacy aliases and the
   `forever`/`wowf` branch pairing are accepted; do not guess a branch when
   results matter.
2. **Prefer an exact read** when the CASC path or FileDataID is known:
   `wow-casc read --storage '<WoW>/Data' --path '<casc-path>' --json` or
   `--fdid <id>`. Record `buildNumber`, product, branch, locale, and hash with
   any artifact used as evidence.
3. **Write binary output directly to a file.** Use `--output <file>` for BLP,
   PNG, audio, DB2, or other binary assets; never ask for base64 in model
   context. Existing files need `--force` before overwrite.
4. **Use `find` only when the path is unknown.** Listfile loading is lazy.
   Specify a likely branch and a small `--max-results`. Treat every match as a
   **candidate** until proved readable with `--only-available`, `--verify`, or
   an exact `read`/`verify`. `--only-available` returns only readable files;
   `--verify` annotates returned candidates.
5. **Use `grep` for text search** over readable content, then read the exact
   path. For large assets, use byte-range slicing rather than dumping whole
   files, and keep outputs narrow.
6. **Use `extract` for batches** instead of dozens of single-file reads.
   Manifests accept one CASC path per line, ignoring blank lines and `#`
   comments. Paths are confined to `--output-dir`; never try to escape it.
7. **Use codecs for derived output:** BLP to PNG, DB2 to JSON (with a DBD schema
   for named fields), and DBD validation/inspection. Raw `read`/`extract`
   remain byte-exact; codecs never replace raw provenance.
8. **Respect offline and cache state.** Use `--offline` when network access is
   not allowed; supply `--listfile` or DBD files explicitly if the cache lacks
   them. Do not delete or bypass a working cache to force a download.
9. **Use the daemon deliberately.** The default daemon improves repeat CLI
   calls and exits after 5 minutes idle. Use `--no-daemon` when isolation is
   required, and `daemon status`/`daemon stop` to inspect or stop a worker.
10. **Use MCP only when the host has no Shell** and exposes the built-in stdio
    MCP server. Preserve the compatible `casc_open`, `casc_find`, `casc_read`,
    and `casc_close` calls, and close every handle with `casc_close` when done.
11. **Do not install dependencies automatically.** If the binary is missing,
    ask the user to provide or build it. Never embed private paths,
    credentials, or private workspace references in outputs or documentation.

See [README.md](README.md) for complete command parameters, MCP compatibility,
codec details, cache/offline behavior, and testing instructions. Validation
evidence belongs in [docs/VALIDATION.md](docs/VALIDATION.md).
