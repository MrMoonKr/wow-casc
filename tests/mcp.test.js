'use strict';

const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const test = require('node:test');
const { Client } = require('@modelcontextprotocol/sdk/client/index.js');
const { InMemoryTransport } = require('@modelcontextprotocol/sdk/inMemory.js');
const { StdioClientTransport } = require('@modelcontextprotocol/sdk/client/stdio.js');
const core = require('../src/casc-core');
const { createMcpServer, getToolDefinitions } = require('../mcp/server');

test('MCP exposes the compatible four tools and key input schemas', () => {
  const tools = getToolDefinitions();
  assert.deepEqual(tools.map(tool => tool.name), ['casc_open', 'casc_find', 'casc_read', 'casc_close']);
  const schemas = Object.fromEntries(tools.map(tool => [tool.name, tool.inputSchema]));
  assert.deepEqual(schemas.casc_open.required, ['storagePath']);
  assert.deepEqual(schemas.casc_find.required, ['handleId', 'mask']);
  assert.deepEqual(Object.keys(schemas.casc_find.properties), [
    'handleId', 'mask', 'listfilePath', 'maxResults', 'branch',
    'environment', 'flavor', 'productFlavor', 'clientFlavor', 'verify'
  ]);
  assert.deepEqual(schemas.casc_read.required, ['handleId', 'filePath']);
  assert.deepEqual(schemas.casc_close.required, ['handleId']);
  assert.deepEqual(tools.map(tool => tool.annotations), [
    { readOnlyHint: false, destructiveHint: false, idempotentHint: false, openWorldHint: true, title: 'Open WoW CASC storage handle' },
    { readOnlyHint: true, destructiveHint: false, idempotentHint: true, openWorldHint: true, title: 'Find files in CASC storage by wildcard (JS pre-filter)' },
    { readOnlyHint: true, destructiveHint: false, idempotentHint: true, openWorldHint: true, title: 'Read file from CASC storage' },
    { readOnlyHint: false, destructiveHint: true, idempotentHint: true, openWorldHint: false, title: 'Close CASC storage handle' }
  ]);
});

test('MCP initialize and tools/list work over stdio', async () => {
  const client = new Client({ name: 'wow-casc-test', version: '1.0.0' });
  try {
    await client.connect(new StdioClientTransport({
      command: process.execPath,
      args: [path.join(__dirname, '..', 'index.js')],
      cwd: path.join(__dirname, '..'),
      stderr: 'pipe'
    }));
    assert.deepEqual(client.getServerVersion(), { name: 'wow-casc', version: '1.4.0' });
    const listed = await client.listTools();
    assert.deepEqual(listed.tools.map(tool => tool.name), [
      'casc_open', 'casc_find', 'casc_read', 'casc_close'
    ]);
  } finally {
    await client.close().catch(() => {});
  }
});

test('MCP representative calls preserve open, find, read, truncation, and idempotent close behavior', async () => {
  const largeText = Buffer.from('x'.repeat(110 * 1024));
  const session = {
    info: { codeName: 'wow', buildNumber: 69382, localFileCount: 123, storagePath: 'fixture' },
    async read(filePath) {
      const buffer = filePath.endsWith('large.lua') ? largeText : Buffer.from([0, 1, 2, 3]);
      return {
        path: filePath,
        buffer,
        size: buffer.length,
        encoding: core.isTextBuffer(buffer) ? 'utf8' : 'binary',
        sha256: core.sha256(buffer)
      };
    },
    close() { return true; }
  };
  const server = createMcpServer({
    openStorage: async () => session,
    findFiles: async () => ({
      returned: 1,
      total_count: 1,
      has_more: false,
      listfile: { source: 'user-provided', path: 'fixture.csv' },
      method: 'js-pre-filter',
      listfile_matches: 1,
      verification: { requested: false },
      files: [{ name: 'interface/large.lua', fileDataId: 1, size: null, available: null, _source: 'listfile' }]
    })
  });
  const [clientTransport, serverTransport] = InMemoryTransport.createLinkedPair();
  const client = new Client({ name: 'wow-casc-test', version: '1.0.0' });
  try {
    await Promise.all([server.connect(serverTransport), client.connect(clientTransport)]);
    const opened = JSON.parse((await client.callTool({
      name: 'casc_open', arguments: { storagePath: 'fixture' }
    })).content[0].text);
    assert.equal(opened.buildNumber, 69382);
    const found = JSON.parse((await client.callTool({
      name: 'casc_find', arguments: { handleId: opened.handleId, mask: '*.lua' }
    })).content[0].text);
    assert.equal(found.files.length, 1);
    const text = JSON.parse((await client.callTool({
      name: 'casc_read', arguments: { handleId: opened.handleId, filePath: 'interface/large.lua' }
    })).content[0].text);
    assert.equal(text.truncated, true);
    assert.equal(text.fullSize, largeText.length);
    const binary = JSON.parse((await client.callTool({
      name: 'casc_read', arguments: { handleId: opened.handleId, filePath: 'interface/a.blp' }
    })).content[0].text);
    assert.equal(binary.encoding, 'base64');
    assert.deepEqual(Buffer.from(binary.data, 'base64'), Buffer.from([0, 1, 2, 3]));
    const firstClose = JSON.parse((await client.callTool({
      name: 'casc_close', arguments: { handleId: opened.handleId }
    })).content[0].text);
    const secondClose = JSON.parse((await client.callTool({
      name: 'casc_close', arguments: { handleId: opened.handleId }
    })).content[0].text);
    assert.equal(firstClose.closed, true);
    assert.equal(secondClose.closed, false);
  } finally {
    await client.close().catch(() => {});
    await server.close().catch(() => {});
  }
});

test('MCP handles expire and release the shared core session', async () => {
  let closeCount = 0;
  const session = {
    info: { codeName: 'wow', buildNumber: 69382, localFileCount: 1, storagePath: 'fixture' },
    close() { closeCount++; }
  };
  const server = createMcpServer({
    openStorage: async () => session,
    handleTtlMs: 10
  });
  const [clientTransport, serverTransport] = InMemoryTransport.createLinkedPair();
  const client = new Client({ name: 'wow-casc-ttl-test', version: '1.0.0' });
  try {
    await Promise.all([server.connect(serverTransport), client.connect(clientTransport)]);
    const opened = JSON.parse((await client.callTool({
      name: 'casc_open', arguments: { storagePath: 'fixture' }
    })).content[0].text);
    await new Promise(resolve => setTimeout(resolve, 30));
    assert.equal(closeCount, 1);
    const closed = JSON.parse((await client.callTool({
      name: 'casc_close', arguments: { handleId: opened.handleId }
    })).content[0].text);
    assert.equal(closed.closed, false);
  } finally {
    await client.close().catch(() => {});
    await server.close().catch(() => {});
  }
});

test('CLI and MCP both depend on the shared core without duplicate CASC imports', () => {
  const root = path.join(__dirname, '..');
  const cliSource = fs.readFileSync(path.join(root, 'scripts', 'wow-casc.js'), 'utf8');
  const mcpSource = fs.readFileSync(path.join(root, 'mcp', 'server.js'), 'utf8');
  const coreSource = fs.readFileSync(path.join(root, 'src', 'casc-core.js'), 'utf8');
  assert.match(cliSource, /require\('\.\.\/src\/casc-core'\)/);
  assert.match(mcpSource, /require\('\.\.\/src\/casc-core'\)/);
  assert.match(coreSource, /require\('@jamiephan\/casclib'\)/);
  assert.doesNotMatch(cliSource, /@jamiephan\/casclib|wildcardToRegex|ensureListfile/);
  assert.doesNotMatch(mcpSource, /require\('@jamiephan\/casclib'\)|fs\.createReadStream|function wildcardToRegex/);
});
