'use strict';

const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const test = require('node:test');
const core = require('../src/casc-core');

test('wildcard matching is case-insensitive and supports * and ?', () => {
  const regex = core.wildcardToRegex('Interface/*/File?.lua');
  assert.equal(regex.test('interface/AddOns/File1.lua'), true);
  assert.equal(regex.test('INTERFACE/shared/FileA.LUA'), true);
  assert.equal(regex.test('interface/shared/File12.lua'), false);
});

test('branch aliases and conservative filtering remain compatible', () => {
  const retail = core.resolveBranchFilter({ flavor: 'retail' });
  assert.equal(retail.branch, 'mainline');
  assert.equal(core.matchesBranchFilter('interface/addons/x/mainline/a.lua', retail), true);
  assert.equal(core.matchesBranchFilter('interface/addons/x/shared/a.lua', retail), true);
  assert.equal(core.matchesBranchFilter('interface/addons/x/classic/a.lua', retail), false);
  assert.equal(core.matchesBranchFilter('interface/generic/a.lua', retail), true);
  assert.throws(
    () => core.resolveBranchFilter({ branch: 'retail', flavor: 'classic' }),
    /Conflicting branch filters/
  );
});

test('listfile lines and manifests are parsed without comments or blank lines', () => {
  assert.deepEqual(core.parseListfileLine('123;interface/file.lua'), {
    fileDataId: 123,
    name: 'interface/file.lua'
  });
  assert.equal(core.parseListfileLine('not-a-row'), null);
  assert.deepEqual(
    core.parseManifest('\n# comment\ninterface/a.lua\r\n  interface/b.blp  \n'),
    ['interface/a.lua', 'interface/b.blp']
  );
});

test('find reports total counts while limiting returned candidates', async () => {
  const temp = fs.mkdtempSync(path.join(os.tmpdir(), 'wow-casc-core-'));
  const listfile = path.join(temp, 'listfile.csv');
  fs.writeFileSync(listfile, [
    '1;interface/addons/a/mainline/one.lua',
    '2;interface/addons/a/mainline/two.lua',
    '3;interface/addons/a/mainline/three.lua',
    '4;interface/addons/a/classic/other.lua'
  ].join('\n'));
  try {
    const session = {
      verify: async fileName => ({ available: true, size: fileName.length, verification: 'readable' })
    };
    const result = await core.findFiles(session, {
      mask: 'interface/addons/a/*/*.lua',
      branch: 'retail',
      verify: true,
      maxResults: 2,
      listfilePath: listfile
    });
    assert.equal(result.returned, 2);
    assert.equal(result.total_count, 3);
    assert.equal(result.has_more, true);
    assert.equal(result.listfile_matches, 4);
    assert.equal(result.branchFilter.skipped, 1);
    assert.equal(result.files.every(file => file.available), true);
  } finally {
    fs.rmSync(temp, { recursive: true, force: true });
  }
});

test('storage paths are normalized and output paths cannot escape', () => {
  assert.equal(core.normalizeStoragePath('.'), path.resolve('.'));
  const safe = core.resolveSafeOutputPath('output', 'interface/tooltips/chatbubble.blp');
  assert.equal(safe.relative, 'interface/tooltips/chatbubble.blp');
  assert.equal(safe.target.startsWith(path.resolve('output')), true);
  for (const unsafe of ['../outside', '/absolute/file', 'C:\\absolute\\file', 'folder/../outside', 'name:stream']) {
    assert.throws(() => core.resolveSafeOutputPath('output', unsafe), /Unsafe|escapes/);
  }
});

test('existing symbolic links or junctions cannot redirect extraction', async t => {
  const temp = fs.mkdtempSync(path.join(os.tmpdir(), 'wow-casc-link-'));
  const root = path.join(temp, 'root');
  const outside = path.join(temp, 'outside');
  fs.mkdirSync(root);
  fs.mkdirSync(outside);
  const link = path.join(root, 'interface');
  try {
    try {
      fs.symlinkSync(outside, link, process.platform === 'win32' ? 'junction' : 'dir');
    } catch (error) {
      if (error.code === 'EPERM' || error.code === 'EACCES') {
        t.skip(`symbolic-link creation is unavailable: ${error.code}`);
        return;
      }
      throw error;
    }
    const safe = core.resolveSafeOutputPath(root, 'interface/a.txt');
    await assert.rejects(
      () => core.assertNoOutputLinkEscape(safe.root, safe.target),
      /symbolic link or junction/
    );
  } finally {
    fs.rmSync(temp, { recursive: true, force: true });
  }
});

test('CASC files are closed after successful and failed reads', async () => {
  let closes = 0;
  const success = new core.CascSession({
    openFile() {
      return { readAll: () => Buffer.from('hello'), close: () => { closes++; } };
    },
    close() {}
  }, path.resolve('storage'), { codeName: 'wow', buildNumber: 1, localFileCount: 2 });
  const read = await success.read('interface/a.txt');
  assert.equal(read.encoding, 'utf8');
  assert.equal(read.sha256, core.sha256(Buffer.from('hello')));
  assert.equal(closes, 1);

  const failure = new core.CascSession({
    openFile() {
      return { readAll: () => { throw new Error('broken read'); }, close: () => { closes++; } };
    },
    close() {}
  }, path.resolve('storage'), { codeName: 'wow', buildNumber: 1, localFileCount: 2 });
  await assert.rejects(() => failure.read('interface/b.txt'), /broken read/);
  assert.equal(closes, 2);
});

test('storage open returns build metadata, normalizes paths, and closes idempotently', async () => {
  let openedPath;
  let closeCount = 0;
  const session = await core.openStorage('.', {
    storageFactory: () => ({
      open(value) { openedPath = value; },
      getStorageInfo(infoClass) {
        return infoClass === 0
          ? { fileCount: 77 }
          : { codeName: 'wow', buildNumber: 69382 };
      },
      close() { closeCount++; }
    })
  });
  assert.equal(openedPath, path.resolve('.'));
  assert.deepEqual(session.info, {
    codeName: 'wow',
    buildNumber: 69382,
    localFileCount: 77,
    storagePath: path.resolve('.')
  });
  assert.equal(session.close(), true);
  assert.equal(session.close(), false);
  assert.equal(closeCount, 1);
});

test('storage open errors retain the operation, path, and underlying cause', async () => {
  let closeCount = 0;
  await assert.rejects(
    () => core.openStorage('fixture-storage', {
      storageFactory: () => ({
        open() { throw new Error('native cause'); },
        close() { closeCount++; }
      })
    }),
    error => {
      assert.match(error.message, /Open CASC storage/);
      assert.match(error.message, /fixture-storage/);
      assert.match(error.message, /native cause/);
      assert.equal(error.cause.message, 'native cause');
      return true;
    }
  );
  assert.equal(closeCount, 1);
});

test('fresh listfile cache is reused and stale cache survives download failure', async () => {
  const temp = fs.mkdtempSync(path.join(os.tmpdir(), 'wow-casc-listfile-'));
  const cachePath = path.join(temp, 'community-listfile.csv');
  fs.writeFileSync(cachePath, '1;interface/a.lua\n');
  try {
    core.resetListfileStateForTests();
    let fetched = false;
    const fresh = await core.ensureListfile({
      cachePath,
      now: () => fs.statSync(cachePath).mtimeMs,
      fetchImpl: async () => { fetched = true; throw new Error('should not fetch'); }
    });
    assert.equal(fresh, cachePath);
    assert.equal(fetched, false);

    core.resetListfileStateForTests();
    const stale = await core.ensureListfile({
      cachePath,
      now: () => fs.statSync(cachePath).mtimeMs + core.LISTFILE_MAX_AGE_MS + 1,
      fetchImpl: async () => { throw new Error('offline'); }
    });
    assert.equal(stale, cachePath);
  } finally {
    core.resetListfileStateForTests();
    fs.rmSync(temp, { recursive: true, force: true });
  }
});

test('listfile downloads are size-validated before replacing a stale cache', async () => {
  const { Readable } = require('node:stream');
  const temp = fs.mkdtempSync(path.join(os.tmpdir(), 'wow-casc-listfile-size-'));
  const cachePath = path.join(temp, 'community-listfile.csv');
  const staleContent = '1;interface/stale.lua\n';
  fs.writeFileSync(cachePath, staleContent);
  try {
    core.resetListfileStateForTests();
    const result = await core.ensureListfile({
      cachePath,
      now: () => fs.statSync(cachePath).mtimeMs + core.LISTFILE_MAX_AGE_MS + 1,
      fetchImpl: async () => ({
        ok: true,
        status: 200,
        statusText: 'OK',
        headers: { get: name => name === 'content-length' ? '2048' : null },
        body: Readable.from(Buffer.from('too small'))
      })
    });
    assert.equal(result, cachePath);
    assert.equal(fs.readFileSync(cachePath, 'utf8'), staleContent);
    assert.equal(fs.existsSync(`${cachePath}.tmp`), false);
  } finally {
    core.resetListfileStateForTests();
    fs.rmSync(temp, { recursive: true, force: true });
  }
});

test('timeout errors name the operation', async () => {
  await assert.rejects(
    () => core.withTimeout(new Promise(() => {}), 5, 'fixture read'),
    /fixture read timed out after 5 ms/
  );
});
