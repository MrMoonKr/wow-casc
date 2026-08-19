'use strict';

const crypto = require('crypto');
const fs = require('fs');
const path = require('path');
const readline = require('readline');
const { pipeline } = require('stream/promises');
const { stat, rename, unlink } = require('fs/promises');
const casclib = require('@jamiephan/casclib');

const { Storage, CascStorageInfoClass } = casclib;

const READ_TIMEOUT_MS = 30_000;
const FIND_TIMEOUT_MS = 60_000;
const LISTFILE_URL = 'https://github.com/wowdev/wow-listfile/releases/latest/download/community-listfile.csv';
const LISTFILE_CACHE = path.join(__dirname, '..', 'community-listfile.csv');
const LISTFILE_MAX_AGE_MS = 24 * 60 * 60 * 1000;
const DEFAULT_MAX_RESULTS = 200;
const MAX_RESULTS = 1000;
const MIN_LISTFILE_BYTES = 1024;

const BRANCH_INPUT_FIELDS = ['branch', 'environment', 'flavor', 'productFlavor', 'clientFlavor'];
const BRANCH_ALIASES = new Map([
  ['retail', 'mainline'],
  ['mainline', 'mainline'],
  ['live', 'mainline'],
  ['wow', 'mainline'],
  ['ptr', 'ptr'],
  ['retail_ptr', 'ptr'],
  ['wowt', 'ptr'],
  ['beta', 'ptr'],
  ['classic', 'classic'],
  ['wow_classic', 'classic'],
  ['vanilla', 'vanilla'],
  ['era', 'vanilla'],
  ['classic_era', 'vanilla'],
  ['classicera', 'vanilla'],
  ['wow_classic_era', 'vanilla'],
  ['tbc', 'tbc'],
  ['bc', 'tbc'],
  ['bcc', 'tbc'],
  ['burning_crusade', 'tbc'],
  ['wrath', 'wrath'],
  ['wotlk', 'wrath'],
  ['cata', 'cata'],
  ['cataclysm', 'cata'],
  ['mists', 'mists'],
  ['mop', 'mists']
]);
const BRANCH_ALLOWED_SEGMENTS = {
  mainline: new Set(['mainline']),
  ptr: new Set(['ptr', 'mainline']),
  classic: new Set(['classic', 'vanilla', 'tbc', 'wrath', 'cata', 'mists']),
  vanilla: new Set(['classic', 'vanilla']),
  tbc: new Set(['classic', 'tbc']),
  wrath: new Set(['classic', 'wrath']),
  cata: new Set(['classic', 'cata']),
  mists: new Set(['classic', 'mists'])
};
const SHARED_BRANCH_SEGMENT = 'shared';

let listfileState = {
  ready: false,
  path: null,
  error: null,
  downloading: null,
  cachePath: null
};

function withTimeout(promise, milliseconds, operation = 'Operation') {
  return new Promise((resolve, reject) => {
    const timer = setTimeout(
      () => reject(new Error(`${operation} timed out after ${milliseconds} ms`)),
      milliseconds
    );
    promise.then(
      value => {
        clearTimeout(timer);
        resolve(value);
      },
      error => {
        clearTimeout(timer);
        reject(error);
      }
    );
  });
}

function errorMessage(error) {
  return error instanceof Error ? error.message : String(error);
}

function operationError(operation, target, error) {
  const suffix = target ? ` ${target}` : '';
  return new Error(`${operation}${suffix} failed: ${errorMessage(error)}`, { cause: error });
}

function normalizeStoragePath(storagePath) {
  if (typeof storagePath !== 'string' || storagePath.trim() === '') {
    throw new Error('storagePath must be a non-empty path.');
  }
  return path.resolve(storagePath.trim());
}

function isTextBuffer(buffer, windowSize = 512) {
  return !buffer.subarray(0, Math.min(windowSize, buffer.length)).includes(0x00);
}

function sha256(buffer) {
  return crypto.createHash('sha256').update(buffer).digest('hex');
}

function wildcardToRegex(mask) {
  if (typeof mask !== 'string' || mask === '') {
    throw new Error('mask must be a non-empty string.');
  }
  const escaped = mask.replace(/[.+^${}()|[\]\\]/g, '\\$&');
  return new RegExp(`^${escaped.replace(/\*/g, '.*').replace(/\?/g, '.')}$`, 'i');
}

function branchToken(value) {
  return String(value || '').trim().toLowerCase()
    .replace(/^_+|_+$/g, '')
    .replace(/[\s-]+/g, '_');
}

function normalizeBranch(value) {
  return BRANCH_ALIASES.get(branchToken(value)) || null;
}

function normalizeBranchSegment(segment) {
  const token = branchToken(segment);
  if (token === SHARED_BRANCH_SEGMENT) return SHARED_BRANCH_SEGMENT;
  return BRANCH_ALIASES.get(token) || null;
}

function supportedBranches() {
  return 'retail/mainline, ptr, classic, vanilla, tbc, wrath, cata, mists';
}

function resolveBranchFilter(args = {}) {
  const provided = BRANCH_INPUT_FIELDS
    .map(field => ({ field, value: args[field] }))
    .filter(({ value }) => value !== undefined && value !== null && String(value).trim() !== '');

  if (provided.length === 0) return null;

  const resolved = provided.map(({ field, value }) => {
    const branch = normalizeBranch(value);
    if (!branch) {
      throw new Error(
        `Unsupported ${field} value "${value}". Supported branch filters: ${supportedBranches()}.`
      );
    }
    return { field, value: String(value), branch };
  });
  const branches = [...new Set(resolved.map(item => item.branch))];
  if (branches.length > 1) {
    const details = resolved.map(item => `${item.field}=${item.value} -> ${item.branch}`).join(', ');
    throw new Error(`Conflicting branch filters: ${details}. Provide one client branch/flavor.`);
  }

  const branch = branches[0];
  return {
    branch,
    inputs: resolved.map(({ field, value }) => ({ field, value })),
    acceptedSegments: [...BRANCH_ALLOWED_SEGMENTS[branch], SHARED_BRANCH_SEGMENT],
    genericPathsIncluded: true
  };
}

function branchSegmentsForPath(fileName) {
  return fileName
    .replace(/\\/g, '/')
    .split('/')
    .map(normalizeBranchSegment)
    .filter(Boolean);
}

function matchesBranchFilter(fileName, branchFilter) {
  if (!branchFilter) return true;
  const explicitSegments = branchSegmentsForPath(fileName)
    .filter(segment => segment !== SHARED_BRANCH_SEGMENT);
  if (explicitSegments.length === 0) return true;
  const allowed = BRANCH_ALLOWED_SEGMENTS[branchFilter.branch];
  return explicitSegments.every(segment => allowed.has(segment));
}

function parseListfileLine(line) {
  const separator = line.indexOf(';');
  if (separator === -1) return null;
  const name = line.slice(separator + 1).trim();
  if (!name) return null;
  return {
    fileDataId: Number.parseInt(line.slice(0, separator), 10) || 0,
    name
  };
}

function normalizeMaxResults(value, defaultValue = DEFAULT_MAX_RESULTS) {
  if (value === undefined || value === null || value === '') return defaultValue;
  const number = Number(value);
  if (!Number.isFinite(number)) return defaultValue;
  return Math.min(Math.max(Math.trunc(number), 0), MAX_RESULTS);
}

function resetListfileStateForTests() {
  listfileState = {
    ready: false,
    path: null,
    error: null,
    downloading: null,
    cachePath: null
  };
}

function listfileStatus(cachePath = LISTFILE_CACHE) {
  if (listfileState.path) {
    return {
      source: 'auto-downloaded',
      path: listfileState.path,
      status: 'available',
      note: `cached at ${listfileState.path}`
    };
  }
  if (listfileState.error) {
    return {
      source: 'auto-download',
      status: 'unavailable',
      error: listfileState.error,
      hint: 'Download failed. Provide listfilePath manually or check network.'
    };
  }
  return {
    source: 'auto-download',
    status: 'unknown',
    path: cachePath,
    hint: 'Listfile not yet resolved.'
  };
}

async function ensureListfile(options = {}) {
  const cachePath = options.cachePath || LISTFILE_CACHE;
  const fetchImpl = options.fetchImpl || globalThis.fetch;
  const now = options.now || Date.now;
  const timeoutMs = options.timeoutMs || READ_TIMEOUT_MS;
  const url = options.url || LISTFILE_URL;
  const userAgent = options.userAgent || 'wow-casc/1.4.0';

  if (listfileState.cachePath !== cachePath) resetListfileStateForTests();
  listfileState.cachePath = cachePath;
  if (listfileState.ready) return listfileState.path;
  if (listfileState.downloading) {
    await listfileState.downloading.catch(() => {});
    return listfileState.path;
  }

  listfileState.downloading = (async () => {
    try {
      let stale = true;
      try {
        const existing = await stat(cachePath);
        stale = (now() - existing.mtimeMs) > LISTFILE_MAX_AGE_MS;
        listfileState.path = cachePath;
        if (!stale) return;
      } catch (_) {
        // No cache is available.
      }

      const response = await withTimeout(
        fetchImpl(url, {
          redirect: 'follow',
          headers: { 'User-Agent': userAgent }
        }),
        timeoutMs,
        'Listfile download'
      );
      if (!response.ok) {
        if (listfileState.path) return;
        throw new Error(`HTTP ${response.status} ${response.statusText}`);
      }

      const expectedSize = Number.parseInt(response.headers.get('content-length'), 10);
      const temporaryPath = `${cachePath}.tmp`;
      await pipeline(response.body, fs.createWriteStream(temporaryPath));
      const downloaded = await stat(temporaryPath);
      if (downloaded.size < MIN_LISTFILE_BYTES) {
        await unlink(temporaryPath).catch(() => {});
        throw new Error(`Downloaded listfile is unexpectedly small: ${downloaded.size} bytes.`);
      }
      if (expectedSize && downloaded.size !== expectedSize) {
        await unlink(temporaryPath).catch(() => {});
        throw new Error(
          `Downloaded listfile size mismatch: expected ${expectedSize} bytes, got ${downloaded.size}. ` +
          'Keeping cached listfile.'
        );
      }
      await rename(temporaryPath, cachePath);
      listfileState.path = cachePath;
      listfileState.error = null;
    } catch (error) {
      listfileState.error = errorMessage(error);
      await unlink(`${cachePath}.tmp`).catch(() => {});
      if (!listfileState.path) return;
    }
  })();

  await listfileState.downloading.catch(() => {});
  listfileState.downloading = null;
  listfileState.ready = true;
  return listfileState.path;
}

async function resolveListfile(listfilePath, options = {}) {
  if (listfilePath) {
    return {
      path: path.resolve(listfilePath),
      metadata: { source: 'user-provided', path: listfilePath }
    };
  }
  const cachePath = options.cachePath || LISTFILE_CACHE;
  const resolvedPath = await ensureListfile(options);
  if (!resolvedPath) {
    throw new Error(
      'No listfile available. Provide listfilePath parameter or ensure network access for auto-download. ' +
      'Without a listfile, file names cannot be resolved.'
    );
  }
  return { path: resolvedPath, metadata: listfileStatus(cachePath) };
}

class CascSession {
  constructor(storage, storagePath, info, timeoutMs = READ_TIMEOUT_MS) {
    this.storage = storage;
    this.storagePath = storagePath;
    this.info = Object.freeze({ ...info, storagePath });
    this.timeoutMs = timeoutMs;
    this.closed = false;
  }

  async read(filePath) {
    if (this.closed) throw new Error('CASC storage is closed.');
    let file;
    try {
      file = this.storage.openFile(filePath);
      const buffer = await withTimeout(
        Promise.resolve().then(() => file.readAll()),
        this.timeoutMs,
        `Read ${filePath}`
      );
      return {
        path: filePath,
        buffer,
        size: buffer.length,
        encoding: isTextBuffer(buffer) ? 'utf8' : 'binary',
        sha256: sha256(buffer)
      };
    } catch (error) {
      throw operationError('Read CASC path', filePath, error);
    } finally {
      if (file) {
        try { file.close(); } catch (_) {}
      }
    }
  }

  async verify(filePath) {
    try {
      const result = await this.read(filePath);
      return { available: true, size: result.size, verification: 'readable' };
    } catch (error) {
      return {
        available: false,
        size: null,
        verification: 'unreadable',
        verifyError: errorMessage(error)
      };
    }
  }

  close() {
    if (this.closed) return false;
    try {
      this.storage.close();
    } catch (error) {
      throw operationError('Close CASC storage', this.storagePath, error);
    } finally {
      this.closed = true;
    }
    return true;
  }
}

async function openStorage(storagePath, options = {}) {
  const normalizedPath = normalizeStoragePath(storagePath);
  const timeoutMs = options.timeoutMs || READ_TIMEOUT_MS;
  const storage = options.storageFactory ? options.storageFactory() : new Storage();
  try {
    await withTimeout(
      Promise.resolve().then(() => storage.open(normalizedPath)),
      timeoutMs,
      `Open CASC storage ${normalizedPath}`
    );
    const localCount = storage.getStorageInfo(CascStorageInfoClass.LocalFileCount);
    const product = storage.getStorageInfo(CascStorageInfoClass.Product);
    return new CascSession(storage, normalizedPath, {
      localFileCount: localCount.fileCount,
      codeName: product.codeName,
      buildNumber: product.buildNumber
    }, timeoutMs);
  } catch (error) {
    try { storage.close(); } catch (_) {}
    throw operationError('Open CASC storage', normalizedPath, error);
  }
}

async function findFiles(session, args, options = {}) {
  const maxResults = normalizeMaxResults(args.maxResults);
  const regex = wildcardToRegex(args.mask);
  const branchFilter = resolveBranchFilter(args);
  const verify = args.verify === true;
  const resolved = await resolveListfile(args.listfilePath, options);
  const results = [];
  let totalCount = 0;
  let listfileMatchCount = 0;
  let branchSkipped = 0;

  try {
    const input = fs.createReadStream(resolved.path, { encoding: 'utf8' });
    const lines = readline.createInterface({ input, crlfDelay: Infinity });
    for await (const line of lines) {
      const item = parseListfileLine(line);
      if (!item || !regex.test(item.name)) continue;
      listfileMatchCount++;
      if (!matchesBranchFilter(item.name, branchFilter)) {
        branchSkipped++;
        continue;
      }
      totalCount++;
      if (results.length < maxResults) {
        results.push({
          name: item.name,
          fileDataId: item.fileDataId,
          size: null,
          available: null,
          _source: 'listfile'
        });
      }
    }
  } catch (error) {
    throw operationError('Search listfile', resolved.path, error);
  }

  if (verify) {
    for (const result of results) {
      Object.assign(result, await session.verify(result.name));
    }
  }

  const hasMore = totalCount > maxResults;
  return {
    returned: results.length,
    total_count: totalCount,
    has_more: hasMore,
    listfile: resolved.metadata,
    method: 'js-pre-filter',
    listfile_matches: listfileMatchCount,
    ...(branchFilter && {
      branchFilter: {
        branch: branchFilter.branch,
        inputs: branchFilter.inputs,
        acceptedSegments: branchFilter.acceptedSegments,
        genericPathsIncluded: branchFilter.genericPathsIncluded,
        skipped: branchSkipped
      }
    }),
    verification: verify
      ? {
          requested: true,
          checked: results.length,
          note: 'Readable check applied only to returned candidates. Read the exact path for content and source citation.'
        }
      : {
          requested: false,
          note: 'Results are listfile candidates only. Use verify=true or read the exact path before treating a path as readable.'
        },
    ...(hasMore && {
      hint: `${totalCount - maxResults} more files match. Narrow your mask or increase maxResults (max 1000).`
    }),
    files: results
  };
}

function normalizeCascRelativePath(cascPath) {
  if (typeof cascPath !== 'string' || cascPath.trim() === '') {
    throw new Error('CASC path must be a non-empty string.');
  }
  const value = cascPath.trim().replace(/\\/g, '/');
  if (value.includes('\0') || path.posix.isAbsolute(value) || path.win32.isAbsolute(value)) {
    throw new Error(`Unsafe CASC output path: ${cascPath}`);
  }
  const segments = value.split('/');
  if (segments.some(segment => segment === '' || segment === '.' || segment === '..' || segment.includes(':'))) {
    throw new Error(`Unsafe CASC output path: ${cascPath}`);
  }
  return segments.join('/');
}

function resolveSafeOutputPath(outputDirectory, cascPath) {
  const root = path.resolve(outputDirectory);
  const relative = normalizeCascRelativePath(cascPath);
  const target = path.resolve(root, ...relative.split('/'));
  const relation = path.relative(root, target);
  if (relation.startsWith('..') || path.isAbsolute(relation)) {
    throw new Error(`CASC path escapes output directory: ${cascPath}`);
  }
  return { root, relative, target };
}

async function assertNoOutputLinkEscape(root, target, fsModule = fs) {
  try {
    const rootEntry = await fsModule.promises.lstat(root);
    if (rootEntry.isSymbolicLink()) {
      throw new Error(`Output path contains a symbolic link or junction: ${root}`);
    }
  } catch (error) {
    if (!error || error.code !== 'ENOENT') throw error;
  }
  const relation = path.relative(root, target);
  const segments = relation.split(path.sep).filter(Boolean);
  let current = root;
  for (const segment of segments) {
    current = path.join(current, segment);
    try {
      const entry = await fsModule.promises.lstat(current);
      if (entry.isSymbolicLink()) {
        throw new Error(`Output path contains a symbolic link or junction: ${current}`);
      }
    } catch (error) {
      if (error && error.code === 'ENOENT') return;
      throw error;
    }
  }
}

function parseManifest(text) {
  return String(text)
    .split(/\r?\n/)
    .map(line => line.trim())
    .filter(line => line && !line.startsWith('#'));
}

module.exports = {
  BRANCH_INPUT_FIELDS,
  DEFAULT_MAX_RESULTS,
  FIND_TIMEOUT_MS,
  LISTFILE_CACHE,
  LISTFILE_MAX_AGE_MS,
  LISTFILE_URL,
  MAX_RESULTS,
  READ_TIMEOUT_MS,
  CascSession,
  assertNoOutputLinkEscape,
  ensureListfile,
  findFiles,
  isTextBuffer,
  matchesBranchFilter,
  normalizeBranch,
  normalizeCascRelativePath,
  normalizeMaxResults,
  normalizeStoragePath,
  openStorage,
  parseListfileLine,
  parseManifest,
  resetListfileStateForTests,
  resolveBranchFilter,
  resolveListfile,
  resolveSafeOutputPath,
  sha256,
  supportedBranches,
  wildcardToRegex,
  withTimeout
};
