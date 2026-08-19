'use strict';

const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const test = require('node:test');
const core = require('../src/casc-core');
const cli = require('../scripts/wow-casc');

function capture() {
  let value = '';
  return { write(chunk) { value += String(chunk); }, get value() { return value; } };
}

function fakeCore(files = {}) {
  return {
    ...core,
    async openStorage(storagePath) {
      return {
        info: {
          codeName: 'wow',
          buildNumber: 69382,
          localFileCount: 42,
          storagePath: path.resolve(storagePath)
        },
        async read(cascPath) {
          if (!(cascPath in files)) throw new Error(`missing ${cascPath}`);
          const buffer = files[cascPath];
          return {
            path: cascPath,
            buffer,
            size: buffer.length,
            encoding: core.isTextBuffer(buffer) ? 'utf8' : 'binary',
            sha256: core.sha256(buffer)
          };
        },
        close() {}
      };
    }
  };
}

test('CLI argument errors use a nonzero exit code and stderr', async () => {
  const stdout = capture();
  const stderr = capture();
  const code = await cli.run(['info'], { core: fakeCore(), stdout, stderr });
  assert.equal(code, 1);
  assert.equal(stdout.value, '');
  assert.match(stderr.value, /--storage/);
});

test('command-specific argument errors are rejected before opening CASC', async () => {
  let openCount = 0;
  const fixtureCore = {
    ...core,
    async openStorage() { openCount++; throw new Error('should not open'); }
  };
  const stdout = capture();
  const stderr = capture();
  const code = await cli.run([
    'read', '--storage', 'fixture-storage', '--path', 'a', '--path', 'b'
  ], { core: fixtureCore, stdout, stderr });
  assert.equal(code, 1);
  assert.equal(openCount, 0);
  assert.match(stderr.value, /exactly one --path/);
});

test('info emits valid JSON', async () => {
  const stdout = capture();
  const stderr = capture();
  const code = await cli.run(['info', '--storage', 'fixture-storage', '--json'], {
    core: fakeCore(), stdout, stderr
  });
  assert.equal(code, 0);
  assert.equal(stderr.value, '');
  assert.deepEqual(JSON.parse(stdout.value), {
    codeName: 'wow',
    buildNumber: 69382,
    localFileCount: 42,
    storagePath: path.resolve('fixture-storage')
  });
});

test('binary read requires --output', async () => {
  const stdout = capture();
  const stderr = capture();
  const code = await cli.run([
    'read', '--storage', 'fixture-storage', '--path', 'interface/a.blp', '--json'
  ], {
    core: fakeCore({ 'interface/a.blp': Buffer.from([0, 1, 2]) }), stdout, stderr
  });
  assert.equal(code, 1);
  assert.match(stderr.value, /--output/);
  assert.equal(stdout.value, '');
});

test('read passes one string path to the shared core', async () => {
  let receivedPath;
  const fixtureCore = fakeCore({ 'interface/a.txt': Buffer.from('hello') });
  const originalOpen = fixtureCore.openStorage;
  fixtureCore.openStorage = async storagePath => {
    const session = await originalOpen(storagePath);
    const originalRead = session.read;
    session.read = async cascPath => {
      receivedPath = cascPath;
      return originalRead(cascPath);
    };
    return session;
  };
  const stdout = capture();
  const stderr = capture();
  const code = await cli.run([
    'read', '--storage', 'fixture-storage', '--path', 'interface/a.txt', '--json'
  ], { core: fixtureCore, stdout, stderr });
  assert.equal(code, 0);
  assert.equal(receivedPath, 'interface/a.txt');
  assert.equal(JSON.parse(stdout.value).text, 'hello');
  assert.equal(stderr.value, '');
});

test('output files are protected unless --force is used', async () => {
  const temp = fs.mkdtempSync(path.join(os.tmpdir(), 'wow-casc-cli-'));
  const output = path.join(temp, 'file.blp');
  fs.writeFileSync(output, 'old');
  try {
    await assert.rejects(() => cli.writeOutputFile(output, Buffer.from('new'), false), /--force/);
    await cli.writeOutputFile(output, Buffer.from('new'), true);
    assert.equal(fs.readFileSync(output, 'utf8'), 'new');
  } finally {
    fs.rmSync(temp, { recursive: true, force: true });
  }
});

test('extract reports all files and returns nonzero for unsafe or failed paths', async () => {
  const temp = fs.mkdtempSync(path.join(os.tmpdir(), 'wow-casc-extract-'));
  const manifest = path.join(temp, 'paths.txt');
  const outputDirectory = path.join(temp, 'out');
  fs.writeFileSync(manifest, '# fixture\ninterface/a.txt\n../escape.txt\ninterface/missing.txt\n');
  const stdout = capture();
  const stderr = capture();
  try {
    const code = await cli.run([
      'extract', '--storage', 'fixture-storage', '--manifest', manifest,
      '--output-dir', outputDirectory, '--json'
    ], {
      core: fakeCore({ 'interface/a.txt': Buffer.from('hello') }), stdout, stderr
    });
    const result = JSON.parse(stdout.value);
    assert.equal(code, 1);
    assert.equal(stderr.value, '');
    assert.equal(result.requested, 3);
    assert.equal(result.succeeded, 1);
    assert.equal(result.failed, 2);
    assert.equal(
      result.files.filter(file => !file.success).every(file => file.size === null && file.sha256 === null),
      true
    );
    assert.equal(fs.readFileSync(path.join(outputDirectory, 'interface', 'a.txt'), 'utf8'), 'hello');
    assert.equal(fs.existsSync(path.join(temp, 'escape.txt')), false);
  } finally {
    fs.rmSync(temp, { recursive: true, force: true });
  }
});
