#!/usr/bin/env node
'use strict';

const fs = require('fs');
const path = require('path');
const core = require('../src/casc-core');
const packageJson = require('../package.json');

const HELP = `wow-casc ${packageJson.version}

Usage:
  wow-casc info --storage <WoW>\\Data [--json]
  wow-casc find --storage <WoW>\\Data --mask <wildcard> [options] [--json]
  wow-casc read --storage <WoW>\\Data --path <casc-path> [--output <file>] [--force] [--json]
  wow-casc extract --storage <WoW>\\Data [--path <casc-path> ...] [--manifest <file>] --output-dir <dir> [--force] [--json]

Find options:
  --branch <value>           retail/mainline, ptr, classic, vanilla, tbc, wrath, cata, or mists
  --environment <value>      Alias for --branch
  --flavor <value>           Alias for --branch
  --product-flavor <value>   Alias for --branch
  --client-flavor <value>    Alias for --branch
  --verify                   Check whether returned listfile candidates are readable in this build
  --max-results <number>     Default 200, maximum 1000
  --listfile <file>          Use a specific community listfile

General options:
  --json                     Emit JSON metadata (the default for non-text output)
  --help                     Show this help
  --version                  Show the version
`;

const VALUE_OPTIONS = new Map([
  ['storage', 'storage'],
  ['mask', 'mask'],
  ['branch', 'branch'],
  ['environment', 'environment'],
  ['flavor', 'flavor'],
  ['product-flavor', 'productFlavor'],
  ['client-flavor', 'clientFlavor'],
  ['max-results', 'maxResults'],
  ['listfile', 'listfile'],
  ['path', 'path'],
  ['output', 'output'],
  ['manifest', 'manifest'],
  ['output-dir', 'outputDir']
]);
const BOOLEAN_OPTIONS = new Map([
  ['json', 'json'],
  ['verify', 'verify'],
  ['force', 'force'],
  ['help', 'help'],
  ['version', 'version']
]);

function parseArgv(argv) {
  const values = { path: [] };
  let command = null;
  for (let index = 0; index < argv.length; index++) {
    const token = argv[index];
    if (!token.startsWith('--')) {
      if (!command) {
        command = token;
        continue;
      }
      throw new Error(`Unexpected argument: ${token}`);
    }

    const equals = token.indexOf('=');
    const name = token.slice(2, equals === -1 ? undefined : equals);
    const inlineValue = equals === -1 ? undefined : token.slice(equals + 1);
    if (BOOLEAN_OPTIONS.has(name)) {
      if (inlineValue !== undefined) throw new Error(`Option --${name} does not take a value.`);
      values[BOOLEAN_OPTIONS.get(name)] = true;
      continue;
    }
    if (!VALUE_OPTIONS.has(name)) throw new Error(`Unknown option: --${name}`);
    const key = VALUE_OPTIONS.get(name);
    const value = inlineValue === undefined ? argv[++index] : inlineValue;
    if (value === undefined || value.startsWith('--')) {
      throw new Error(`Option --${name} requires a value.`);
    }
    if (key === 'path') {
      values.path.push(value);
    } else {
      if (values[key] !== undefined) throw new Error(`Option --${name} may only be specified once.`);
      values[key] = value;
    }
  }
  return { command, options: values };
}

function requireOption(options, key, flag) {
  if (options[key] === undefined || options[key] === '') {
    throw new Error(`Missing required option: --${flag}`);
  }
  return options[key];
}

function parseMaxResults(value) {
  if (value === undefined) return core.DEFAULT_MAX_RESULTS;
  if (!/^\d+$/.test(String(value))) throw new Error('--max-results must be an integer from 1 to 1000.');
  const number = Number(value);
  if (number < 1 || number > core.MAX_RESULTS) {
    throw new Error('--max-results must be an integer from 1 to 1000.');
  }
  return number;
}

async function writeOutputFile(filePath, buffer, force, fsModule = fs) {
  const target = path.resolve(filePath);
  await fsModule.promises.mkdir(path.dirname(target), { recursive: true });
  try {
    await fsModule.promises.writeFile(target, buffer, { flag: force ? 'w' : 'wx' });
  } catch (error) {
    if (error && error.code === 'EEXIST') {
      throw new Error(`Output exists: ${target}. Use --force to overwrite.`);
    }
    throw new Error(`Write output ${target} failed: ${error.message}`, { cause: error });
  }
  return target;
}

function jsonLine(value) {
  return `${JSON.stringify(value)}\n`;
}

async function run(argv, dependencies = {}) {
  const coreModule = dependencies.core || core;
  const fsModule = dependencies.fs || fs;
  const stdout = dependencies.stdout || process.stdout;
  const stderr = dependencies.stderr || process.stderr;
  let session;

  try {
    const { command, options } = parseArgv(argv);
    if (options.version) {
      stdout.write(`${packageJson.version}\n`);
      return 0;
    }
    if (options.help || !command) {
      stdout.write(HELP);
      return 0;
    }
    if (!['info', 'find', 'read', 'extract'].includes(command)) {
      throw new Error(`Unknown command: ${command}. Use --help for usage.`);
    }

    const storagePath = requireOption(options, 'storage', 'storage');
    let mask;
    let maxResults;
    let cascPath;
    let outputDirectory;
    let requestedPaths;
    if (command === 'find') {
      mask = requireOption(options, 'mask', 'mask');
      maxResults = parseMaxResults(options.maxResults);
    } else if (command === 'read') {
      if (options.path.length !== 1) {
        throw new Error('read requires exactly one --path. Use extract for multiple paths.');
      }
      [cascPath] = options.path;
    } else if (command === 'extract') {
      outputDirectory = requireOption(options, 'outputDir', 'output-dir');
      requestedPaths = [...options.path];
      if (options.manifest) {
        let manifestText;
        try {
          manifestText = await fsModule.promises.readFile(path.resolve(options.manifest), 'utf8');
        } catch (error) {
          throw new Error(`Read manifest ${options.manifest} failed: ${error.message}`, { cause: error });
        }
        requestedPaths.push(...coreModule.parseManifest(manifestText));
      }
      if (requestedPaths.length === 0) {
        throw new Error('extract requires at least one --path or --manifest.');
      }
    }

    session = await coreModule.openStorage(storagePath);

    if (command === 'info') {
      stdout.write(jsonLine({
        codeName: session.info.codeName,
        buildNumber: session.info.buildNumber,
        localFileCount: session.info.localFileCount,
        storagePath: session.info.storagePath
      }));
      return 0;
    }

    if (command === 'find') {
      const result = await coreModule.withTimeout(
        coreModule.findFiles(session, {
          mask,
          maxResults,
          listfilePath: options.listfile,
          branch: options.branch,
          environment: options.environment,
          flavor: options.flavor,
          productFlavor: options.productFlavor,
          clientFlavor: options.clientFlavor,
          verify: options.verify === true
        }),
        coreModule.FIND_TIMEOUT_MS,
        'find'
      );
      stdout.write(jsonLine({
        buildNumber: session.info.buildNumber,
        count: result.returned,
        returned: result.returned,
        total_count: result.total_count,
        has_more: result.has_more,
        pagination: {
          offset: 0,
          limit: maxResults,
          returned: result.returned,
          totalCount: result.total_count,
          hasMore: result.has_more
        },
        listfile: result.listfile,
        method: result.method,
        listfile_matches: result.listfile_matches,
        ...(result.branchFilter && { branchFilter: result.branchFilter }),
        verification: result.verification,
        ...(result.hint && { hint: result.hint }),
        files: result.files
      }));
      return 0;
    }

    if (command === 'read') {
      const result = await session.read(cascPath);
      if (options.output) {
        const outputPath = await writeOutputFile(options.output, result.buffer, options.force, fsModule);
        stdout.write(jsonLine({
          buildNumber: session.info.buildNumber,
          path: cascPath,
          outputPath,
          size: result.size,
          encoding: result.encoding,
          sha256: result.sha256
        }));
        return 0;
      }
      if (result.encoding === 'binary') {
        throw new Error(
          `CASC path ${cascPath} is binary. Specify --output <file> to write the original bytes.`
        );
      }
      const text = result.buffer.toString('utf8');
      if (options.json) {
        stdout.write(jsonLine({
          buildNumber: session.info.buildNumber,
          path: cascPath,
          size: result.size,
          encoding: 'utf8',
          sha256: result.sha256,
          text
        }));
      } else {
        stdout.write(text);
      }
      return 0;
    }

    const files = [];
    for (const cascPath of requestedPaths) {
      try {
        const safe = coreModule.resolveSafeOutputPath(outputDirectory, cascPath);
        await coreModule.assertNoOutputLinkEscape(safe.root, safe.target, fsModule);
        const result = await session.read(cascPath);
        const outputPath = await writeOutputFile(safe.target, result.buffer, options.force, fsModule);
        files.push({
          path: cascPath,
          success: true,
          outputPath,
          size: result.size,
          sha256: result.sha256
        });
      } catch (error) {
        files.push({
          path: cascPath,
          success: false,
          size: null,
          sha256: null,
          error: error.message
        });
      }
    }
    const failed = files.filter(file => !file.success).length;
    stdout.write(jsonLine({
      buildNumber: session.info.buildNumber,
      outputDirectory: path.resolve(outputDirectory),
      requested: files.length,
      succeeded: files.length - failed,
      failed,
      files
    }));
    return failed === 0 ? 0 : 1;
  } catch (error) {
    stderr.write(`Error: ${error.message}\n`);
    return 1;
  } finally {
    if (session) {
      try { session.close(); } catch (error) { stderr.write(`Error: ${error.message}\n`); }
    }
  }
}

if (require.main === module) {
  run(process.argv.slice(2)).then(code => { process.exitCode = code; });
}

module.exports = {
  HELP,
  parseArgv,
  run,
  writeOutputFile
};
