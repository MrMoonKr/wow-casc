# wow-casc

`wow-casc` reads, searches, verifies, and extracts files from a local World of
Warcraft CASC installation. Version 2 is a single Rust binary that provides
both a command-line interface and a built-in stdio MCP server over one shared
CASC and codec core. It does not require Node.js.

> **Pre-release draft:** this README is being reconciled against the built v2
> binary's `--help` and MCP `tools/list`. Command spellings and codec flags
> below are anticipated interfaces until that reconciliation lands. Validation
> results are recorded only in [docs/VALIDATION.md](docs/VALIDATION.md) and
> remain pending until executed.

## Quick start

A WoW storage argument is the WoW **`Data` root**, such as `<WoW>/Data` (on
Windows, `<WoW>\Data`). Do not pass the add-on directory or `_retail_\Data`.

```sh
# List products/builds detected under the storage root
wow-casc products --storage '<WoW>/Data' --json

# Show active build metadata
wow-casc info --storage '<WoW>/Data' --branch retail --json

# Search lazily loaded listfile candidates, narrowed to the active build
wow-casc find --storage '<WoW>/Data' \
  --branch retail \
  --mask 'interface/addons/blizzard_*/mainline/*.lua' \
  --only-available \
  --max-results 20 \
  --json

# Read a known text path
wow-casc read --storage '<WoW>/Data' \
  --path 'interface/addons/blizzard_uiparent/mainline/uiparent.lua' \
  --json

# Write a binary asset directly to a file
wow-casc read --storage '<WoW>/Data' \
  --fdid 123456 \
  --output './chatbubble.blp' \
  --json

# Extract a batch using the active build
wow-casc extract --storage '<WoW>/Data' \
  --manifest './paths.txt' \
  --output-dir './extracted' \
  --json
```

`--storage` accepts a relative or absolute path. Always quote it in shells.
Results and evidence records should include the active `buildNumber`, product,
branch, and locale when applicable.

The root [`SKILL.md`](SKILL.md) is the Agent Skill for tool-using assistants.

## Installation

Release artifacts are single executables for supported Windows, Linux, and
macOS targets. Put the executable on `PATH` as `wow-casc` (or use the platform
executable name directly).

Build from source with a Rust toolchain:

```sh
cargo fetch --locked
cargo build --release --offline --locked
```

The binary is written to `target/release/wow-casc` (`.exe` on Windows). Use
`--offline` after dependencies have been fetched. Live CASC commands require a
local World of Warcraft installation; unit tests do not.

Release artifacts ship the executable together with `LICENSE`,
`docs/THIRD_PARTY.md`, `docs/THIRD_PARTY_RUST.md`, and the retained
`docs/licenses/**` texts. Keep those files with the binary when redistributing.

## Concepts

### Products, branches, and locales

A WoW `Data` root can contain multiple products and branches. Use
`products`/`info` to inspect what is present, then select one client context
explicitly:

```sh
wow-casc products --storage '<WoW>/Data' --json
wow-casc info --storage '<WoW>/Data' \
  --product wow --branch mainline --locale enUS --json
```

- **Product** selects an installed product (for example the base product,
  PTR, or a Classic-family product reported by `products`).
- **Branch** selects the client branch. Legacy names such as `retail`/
  `mainline`, `ptr`, `classic`, `vanilla`, `tbc`, `wrath`, `cata`, and `mists`
  are normalized through one resolver. The `forever` and `wowf` branch names
  are accepted for the Forever client where that product/build is installed.
- **Locale** selects localized resource resolution for the active product.

Branch/selection aliases are validated and conflicting selectors are rejected.
Run `products` on the target installation for the authoritative local list.

### Paths and FileDataIDs

Files can be addressed by CASC path (`--path`) or by numeric FileDataID
(`--fdid`). Both resolve through the active product/branch/locale and report
the same build metadata. Use `fdid` when a numeric ID is known or when the
listfile does not contain a name.

### Candidates versus readable files

The community listfile contains names collected across products and versions.
A listfile match is only a **candidate**. It does not prove that the active
client build contains or can read the path.

- `find` treats listfile rows as candidates by default.
- `--only-available` returns only candidates that can be opened/read in the
  active build.
- `--verify` (or the standalone `verify` operation) checks readability for
  returned candidates and annotates the result.
- An exact `read` is the strongest proof of content and provenance.

Verification applies to returned candidates, not every matching listfile row.

### `buildNumber` provenance

Every evidence record should include `buildNumber` alongside product, branch,
and locale when relevant. Blizzard can move, replace, or remove CASC resources
between client builds, so a path or hash without its build is incomplete
provenance.

## CLI reference

> Command names and option spellings in this section are anticipated until
> reconciled with the built binary. After reconciliation this notice is
> removed and the reference is the source of truth.

### Command summary

| Command or mode | Purpose |
| --- | --- |
| `products` | List products, branches, locales, and builds found under a `Data` root. |
| `info` | Show active build and storage metadata. |
| `read` | Read text or write raw bytes by path or FileDataID; supports byte-range slicing. |
| `extract` | Safely write a batch of paths/FileDataIDs while preserving relative layout. |
| `find` | Lazy listfile wildcard search with branches/locales, `--verify`, and `--only-available`. |
| `verify` | Check whether an exact path or FileDataID is readable in the active build. |
| `grep` | Search text content and report match locations with build provenance. |
| `daemon status`, `daemon stop` | Inspect or stop the local daemon (5-minute idle timeout). |
| `blp` | Decode a BLP texture to PNG. |
| `db2` | Export DB2 rows to JSON, optionally with a DBD schema. |
| `dbd` | Validate or inspect DBD definitions. |
| `cache` | Inspect or manage cached listfile/DBD/derived artifacts. |
| `mcp` | Run the built-in stdio MCP server. |

### General options

| Option | Description |
| --- | --- |
| `--storage <path>` | WoW `Data` root to open (not `_retail_\Data`). |
| `--product <name>` | Select an installed product. |
| `--branch <name>` | Select branch, including legacy aliases and `forever`/`wowf`. |
| `--locale <code>` | Select locale for resource resolution. |
| `--listfile <file>` | Use an explicit community listfile instead of the cache. |
| `--offline` | Never perform network requests; use explicit inputs or cache. |
| `--cache-dir <dir>` | Override the cache directory. |
| `--no-daemon` | Bypass the local daemon for this invocation. |
| `--json` | Emit machine-readable JSON (the default for non-text output). |
| `--help`, `--version` | Show help or version. |

### `products` and `info`

```sh
wow-casc products --storage '<WoW>/Data' --json
wow-casc info --storage '<WoW>/Data' --json
```

`products` enumerates products/branches/build metadata available under the
storage root. `info` reports the active selection's `codeName`, `buildNumber`,
product/branch/locale details, local file count, and normalized storage path.

### `read`

```sh
wow-casc read --storage '<WoW>/Data' --path '<casc-path>' [--json]
wow-casc read --storage '<WoW>/Data' --fdid <id> --output '<file>' [--force] [--json]
```

Text files can be returned directly. Binary files must be written with
`--output`; the CLI writes the original bytes and does not print large binary
data as base64. Existing output files are protected unless `--force` is
supplied. JSON metadata includes build, path/FileDataID, size, encoding (or raw
output marker), and SHA-256.

**Slicing:** read a byte range for large assets or targeted inspection:

```sh
wow-casc read --storage '<WoW>/Data' --path '<casc-path>' \
  --offset 0 --length 4096 --output './slice.bin' --json
```

The exact range option names are reconciled against built help; a byte-range
read never changes the bytes returned for a full read.

### `extract`

```sh
wow-casc extract --storage '<WoW>/Data' \
  --path '<casc-path>' --path '<casc-path>' \
  --output-dir '<dir>' [--force] [--json]

wow-casc extract --storage '<WoW>/Data' \
  --manifest '<paths.txt>' --output-dir '<dir>' [--force] [--json]
```

Repeat `--path`/`--fdid` for explicit items, or provide a manifest with one
CASC path per line. Blank lines and lines beginning with `#` are ignored.
CASC-relative directories are preserved. Absolute paths, `..`, drive/stream
qualifiers, and other output-directory escapes are rejected; links/junctions
that could redirect output outside the target directory are rejected. All
files are reported, and any failure produces a nonzero exit code. Existing
outputs require `--force`.

### `find`

```sh
wow-casc find --storage '<WoW>/Data' \
  --mask '<wildcard>' \
  [--branch <name>] [--product <name>] [--locale <code>] \
  [--verify | --only-available] [--max-results <n>] \
  [--listfile <file>] [--json]
```

- Wildcards are case-insensitive: `*` matches any characters and `?` matches
  one character.
- Listfile loading is lazy and only happens for name-based operations.
- Default limit is 200; maximum is 1000.
- Output includes active build, candidate/returned counts, pagination metadata,
  verification state, and listfile source.
- `--only-available` filters to candidates readable in the active build.
- `--verify` checks returned candidates and annotates availability, size, and
  verification errors.
- `--listfile` overrides the cached community listfile.

### `verify`

```sh
wow-casc verify --storage '<WoW>/Data' --path '<casc-path>' --json
wow-casc verify --storage '<WoW>/Data' --fdid <id> --json
```

Proves whether an exact path or FileDataID is readable in the active build and
reports the build metadata. This is stronger evidence than a listfile match for
an exact path, and separate from `find --verify`, which checks returned
candidates.

### `grep`

```sh
wow-casc grep --storage '<WoW>/Data' \
  --pattern '<text-or-regex>' \
  [--mask '<wildcard>'] [--max-results <n>] [--json]
```

`grep` searches text content in readable files (optionally narrowed by a
wildcard mask and active product/branch/locale) and reports the path, build,
and match locations without turning unreadable listfile candidates into
readable claims. Large binaries should be extracted and inspected as files,
not printed through CLI stdout.

### Daemon, `status`, and `stop`

```sh
wow-casc daemon status --json
wow-casc daemon stop --json
wow-casc read --no-daemon --storage '<WoW>/Data' --path '<casc-path>'
```

The local daemon keeps CASC metadata warm between short CLI calls and exits
after **5 minutes idle**. `--no-daemon` bypasses it for a single invocation.
Use the daemon status/stop commands to inspect or terminate a running worker.
The MCP server is a separate stdio session and is not required to use the
daemon.

### Codecs: BLP, PNG, DB2, JSON, DBD

```sh
# Decode a BLP texture to PNG
wow-casc blp --storage '<WoW>/Data' \
  --path 'interface/tooltips/chatbubble.blp' \
  --output './chatbubble.png' --json

# Export a DB2 table to JSON (optionally using a DBD schema)
wow-casc db2 --storage '<WoW>/Data' \
  --path 'DBFilesClient/Spell.db2' \
  --dbd '<Spell.dbd>' \
  --output './Spell.json' --json

# Validate or inspect a DBD definition
wow-casc dbd --path '<Spell.dbd>' --json
```

Raw `read`/`extract` remain byte-exact; codecs are separate derived operations
with their own outputs. DBD definitions can be supplied explicitly or resolved
from the offline cache; unsupported formats and missing schemas fail with a
nonzero exit code rather than guessed output.

### Cache and offline mode

Cached inputs include the community listfile, DBD definitions, and derived
codec outputs where applicable. A failed refresh keeps a usable older cache;
downloaded listfiles are size-validated before replacing an existing cache.

```sh
wow-casc cache --help
wow-casc find --offline --listfile './community-listfile.csv' \
  --storage '<WoW>/Data' --mask '*.lua' --json
```

`--offline` forbids network access and uses only explicit files or existing
cache entries. Commands that need an uncached network resource fail clearly
instead of silently downloading. Use `--cache-dir` to isolate cache state.

## Built-in stdio MCP server

Start the built-in MCP transport from the same binary:

```sh
wow-casc mcp
```

Example stdio MCP client configuration:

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

The transport command/argument is reconciled against the built binary help.
The server reports metadata name `wow-casc` and version `2.0.0`.

### Compatible tools

The MCP server preserves the four v1 tool names and core behavior:

| Tool | Required inputs | Behavior |
| --- | --- | --- |
| `casc_open` | `storagePath` | Opens CASC storage and returns `handleId`, build/install metadata, TTL, and next-step hints. |
| `casc_find` | `handleId`, `mask` | Finds candidates with optional `listfilePath`, `maxResults` (default 200, max 1000), branch/flavor aliases (`branch`, `environment`, `flavor`, `productFlavor`, `clientFlavor`), and `verify`. Returns files, counts, pagination, listfile metadata, branch filter metadata, and verification state. |
| `casc_read` | `handleId`, `filePath` | Returns UTF-8 text (no NUL bytes) or base64 binary. Text responses over 100 KiB and binary responses over 500 KiB are truncated with `truncated`, `fullSize`, and a hint. |
| `casc_close` | `handleId` | Closes the handle. Repeated close or an expired handle reports `closed: false`. |

Handles expire after 10 minutes of inactivity and release their CASC session.
`casc_find` results are listfile candidates by default (`size`/`available` null);
set `verify: true` or use `casc_read` on an exact path for readability/content
evidence. Additive response fields are compatible; new v2 capabilities are
reported by the built binary's MCP tool list.

## Migration from v1 (Node.js)

- `node scripts/wow-casc.js ...` becomes `wow-casc ...`.
- `node index.js` becomes the built-in stdio MCP transport (`wow-casc mcp`).
- The four MCP tools `casc_open`, `casc_find`, `casc_read`, and `casc_close`
  remain compatible.
- Legacy CLI options such as `--storage`, `--mask`, `--branch`, `--max-results`,
  `--listfile`, `--path`, `--output`, `--manifest`, `--output-dir`, `--force`,
  and `--json` remain available where applicable. New v2 selectors and modes
  (`--product`, `--locale`, `--fdid`, `--only-available`, `--offline`,
  `--no-daemon`, slicing, `grep`, and codecs) are additive.
- v1 listfile cache and codec limitations are replaced by the v2 cache/offline
  model documented above. The Node entry points and dependency tree are not
  part of v2.

## Safety and limits

- Binary data is written to files by the CLI; do not inject base64 blobs into
  model context.
- Extraction paths are confined to the chosen output directory; overwrite
  protection is on by default.
- MCP retains the legacy base64 response and truncation behavior for protocol
  compatibility; use the CLI for full binary output.
- Storage arguments must point at the WoW `Data` root. Keep private paths and
  credentials out of shared logs and documentation.

## Development and tests

```sh
cargo fetch --locked
cargo test --workspace --offline --locked
cargo build --release --offline --locked
```

Offline unit tests do not require a WoW installation. Live dual-client smoke
tests and benchmarks are recorded in [docs/VALIDATION.md](docs/VALIDATION.md).
The CI workflow runs the offline Cargo tests and release builds on Windows,
Linux, and macOS. See [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) and
[docs/DECISIONS.md](docs/DECISIONS.md) for design and rationale.

## License

MIT. See [LICENSE](LICENSE). Third-party notices, including any vendored CASC
engine source, are recorded in [docs/THIRD_PARTY.md](docs/THIRD_PARTY.md).
