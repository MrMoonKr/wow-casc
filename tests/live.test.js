'use strict';

const assert = require('node:assert/strict');
const crypto = require('node:crypto');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { spawnSync } = require('node:child_process');
const test = require('node:test');
const { Client } = require('@modelcontextprotocol/sdk/client/index.js');
const { StdioClientTransport } = require('@modelcontextprotocol/sdk/client/stdio.js');

const root = path.join(__dirname, '..');
const storagePath = process.env.WOW_CASC_DATA;
const baselineBlp = process.env.WOW_CASC_BASELINE_BLP;
const chatBubblePath = 'interface/tooltips/chatbubble.blp';
const textMask = 'interface/addons/blizzard_framexml/mainline/*.lua';

function sha256(buffer) {
  return crypto.createHash('sha256').update(buffer).digest('hex');
}

function runCli(args) {
  return spawnSync(process.execPath, [path.join(root, 'scripts', 'wow-casc.js'), ...args], {
    cwd: root,
    encoding: 'utf8',
    maxBuffer: 20 * 1024 * 1024
  });
}

test('live CLI and MCP use the same current CASC bytes', { skip: !storagePath }, async () => {
  const temp = fs.mkdtempSync(path.join(os.tmpdir(), 'wow-casc-live-'));
  const cliBlp = path.join(temp, 'cli-chatbubble.blp');
  const extractDirectory = path.join(temp, 'extract');
  const manifest = path.join(temp, 'paths.txt');
  const client = new Client({ name: 'wow-casc-live-test', version: '1.0.0' });
  let handleId;
  try {
    const info = runCli(['info', '--storage', storagePath, '--json']);
    assert.equal(info.status, 0, info.stderr);
    const infoJson = JSON.parse(info.stdout);
    assert.equal(Number.isInteger(infoJson.buildNumber) && infoJson.buildNumber > 0, true);

    const find = runCli([
      'find', '--storage', storagePath, '--mask', chatBubblePath,
      '--branch', 'retail', '--verify', '--max-results', '5', '--json'
    ]);
    assert.equal(find.status, 0, find.stderr);
    const findJson = JSON.parse(find.stdout);
    assert.equal(findJson.total_count >= 1, true);
    assert.equal(findJson.files.some(file => file.name.toLowerCase() === chatBubblePath && file.available), true);

    const textFind = runCli([
      'find', '--storage', storagePath, '--mask', textMask,
      '--branch', 'retail', '--verify', '--max-results', '20', '--json'
    ]);
    assert.equal(textFind.status, 0, textFind.stderr);
    const textFindJson = JSON.parse(textFind.stdout);
    const textPath = textFindJson.files.find(file => file.available)?.name;
    assert.equal(typeof textPath, 'string', textFind.stdout);

    const read = runCli([
      'read', '--storage', storagePath, '--path', chatBubblePath,
      '--output', cliBlp, '--json'
    ]);
    assert.equal(read.status, 0, read.stderr);
    const readJson = JSON.parse(read.stdout);
    const cliBytes = fs.readFileSync(cliBlp);
    assert.equal(readJson.size, cliBytes.length);
    assert.equal(readJson.sha256, sha256(cliBytes));
    assert.equal(readJson.encoding, 'binary');
    assert.equal(readJson.truncated, undefined);
    assert.equal(readJson.data, undefined);

    const overwrite = runCli([
      'read', '--storage', storagePath, '--path', chatBubblePath,
      '--output', cliBlp, '--json'
    ]);
    assert.notEqual(overwrite.status, 0);
    assert.match(overwrite.stderr, /--force/);

    fs.writeFileSync(manifest, `# live fixture\n${chatBubblePath}\n${textPath}\n`);
    const extract = runCli([
      'extract', '--storage', storagePath, '--manifest', manifest,
      '--output-dir', extractDirectory, '--json'
    ]);
    assert.equal(extract.status, 0, extract.stderr || extract.stdout);
    const extractJson = JSON.parse(extract.stdout);
    assert.equal(extractJson.failed, 0);
    assert.equal(extractJson.succeeded, 2);

    const text = runCli([
      'read', '--storage', storagePath, '--path', textPath, '--json'
    ]);
    assert.equal(text.status, 0, text.stderr);
    const textJson = JSON.parse(text.stdout);
    assert.equal(textJson.encoding, 'utf8');
    assert.equal(typeof textJson.text, 'string');
    assert.equal(textJson.buildNumber, infoJson.buildNumber);

    await client.connect(new StdioClientTransport({
      command: process.execPath,
      args: [path.join(root, 'index.js')],
      cwd: root,
      stderr: 'pipe'
    }));
    assert.deepEqual(client.getServerVersion(), { name: 'wow-casc', version: '1.4.0' });
    const listed = await client.listTools();
    assert.deepEqual(listed.tools.map(tool => tool.name), [
      'casc_open', 'casc_find', 'casc_read', 'casc_close'
    ]);
    const opened = await client.callTool({ name: 'casc_open', arguments: { storagePath } });
    assert.equal(opened.isError, undefined, opened.content[0].text);
    const openedJson = JSON.parse(opened.content[0].text);
    handleId = openedJson.handleId;
    assert.equal(openedJson.buildNumber, infoJson.buildNumber);

    const mcpFind = await client.callTool({
      name: 'casc_find',
      arguments: { handleId, mask: chatBubblePath, branch: 'retail', verify: true, maxResults: 5 }
    });
    assert.equal(mcpFind.isError, undefined, mcpFind.content[0].text);
    const mcpFindJson = JSON.parse(mcpFind.content[0].text);
    assert.equal(mcpFindJson.files.some(file => file.available), true);

    const mcpRead = await client.callTool({
      name: 'casc_read', arguments: { handleId, filePath: chatBubblePath }
    });
    assert.equal(mcpRead.isError, undefined, mcpRead.content[0].text);
    const mcpReadJson = JSON.parse(mcpRead.content[0].text);
    const mcpBytes = Buffer.from(mcpReadJson.data, 'base64');
    assert.equal(mcpReadJson.truncated, undefined);
    assert.equal(mcpBytes.length, cliBytes.length);
    assert.equal(sha256(mcpBytes), sha256(cliBytes));

    if (baselineBlp) {
      const baselineBytes = fs.readFileSync(baselineBlp);
      assert.equal(baselineBytes.length, cliBytes.length);
      assert.equal(sha256(baselineBytes), sha256(cliBytes));
    }

    const firstClose = await client.callTool({ name: 'casc_close', arguments: { handleId } });
    handleId = null;
    assert.equal(JSON.parse(firstClose.content[0].text).closed, true);
    const secondClose = await client.callTool({ name: 'casc_close', arguments: { handleId: openedJson.handleId } });
    assert.equal(JSON.parse(secondClose.content[0].text).closed, false);
  } finally {
    if (handleId) {
      await client.callTool({ name: 'casc_close', arguments: { handleId } }).catch(() => {});
    }
    await client.close().catch(() => {});
    fs.rmSync(temp, { recursive: true, force: true });
  }
});
