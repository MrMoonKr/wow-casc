'use strict';

const { randomUUID } = require('crypto');
const { Server } = require('@modelcontextprotocol/sdk/server/index.js');
const { StdioServerTransport } = require('@modelcontextprotocol/sdk/server/stdio.js');
const { CallToolRequestSchema, ListToolsRequestSchema } = require('@modelcontextprotocol/sdk/types.js');
const core = require('../src/casc-core');

const HANDLE_TTL_MS = 10 * 60 * 1000;
const MAX_TEXT_BYTES = 100 * 1024;
const MAX_BINARY_BYTES = 500 * 1024;

function getToolDefinitions() {
  return [
    {
      name: 'casc_open',
      description:
        'Open WoW CASC storage. Returns handleId for subsequent calls. ' +
        'storagePath = WoW root Data directory, e.g. "X:\\World of Warcraft\\Data" (not "_retail_\\Data"). ' +
        'Community listfile auto-downloaded on first casc_find (no manual setup needed). ' +
        'Call casc_close when done, or handle auto-expires after 10 minutes.',
      inputSchema: {
        type: 'object',
        properties: {
          storagePath: {
            type: 'string',
            description: 'Absolute path to WoW Data directory (contains "data" subdir with .idx files).'
          }
        },
        required: ['storagePath']
      },
      annotations: {
        readOnlyHint: false,
        destructiveHint: false,
        idempotentHint: false,
        openWorldHint: true,
        title: 'Open WoW CASC storage handle'
      }
    },
    {
      name: 'casc_find',
      description:
        'Find files by wildcard mask. Uses JS pre-filter on community listfile (no native CASC iteration — fast). ' +
        'Community listfile auto-downloaded by default (from wowdev/wow-listfile) — no listfilePath needed. ' +
        'Returns files array + pagination metadata (returned, has_more, total_count). ' +
        'Default results are listfile candidates only: size/available are null. ' +
        'Use branch/flavor filters (retail/mainline, ptr, classic, vanilla, tbc, wrath, cata, mists) to reduce cross-version candidates. ' +
        'Set verify=true to annotate returned candidates with readable/available status from the active CASC handle. ' +
        'Use casc_read on the exact readable path for file content and strong verification.',
      inputSchema: {
        type: 'object',
        properties: {
          handleId: { type: 'string', description: 'Handle ID from casc_open (required for listfile resolution + TTL refresh).' },
          mask: { type: 'string', description: 'Wildcard mask, e.g. "*.lua" or "interface/addons/blizzard_uiparent/mainline/*.lua". Case-insensitive.' },
          listfilePath: { type: 'string', description: 'Optional path to community-listfile.csv for human-readable names.' },
          maxResults: { type: 'number', description: 'Max results (default 200, max 1000).' },
          branch: { type: 'string', description: `Optional client branch filter. Supported: ${core.supportedBranches()}.` },
          environment: { type: 'string', description: `Optional alias for branch. Supported: ${core.supportedBranches()}.` },
          flavor: { type: 'string', description: 'Optional alias for branch/product flavor, e.g. "retail", "mainline", "classic", "wrath".' },
          productFlavor: { type: 'string', description: 'Optional alias for branch/product flavor.' },
          clientFlavor: { type: 'string', description: 'Optional alias for branch/client flavor.' },
          verify: { type: 'boolean', description: 'When true, attempts to open/read each returned candidate and annotates available, size, and verification fields. Default false.' }
        },
        required: ['handleId', 'mask']
      },
      annotations: {
        readOnlyHint: true,
        destructiveHint: false,
        idempotentHint: true,
        openWorldHint: true,
        title: 'Find files in CASC storage by wildcard (JS pre-filter)'
      }
    },
    {
      name: 'casc_read',
      description:
        'Read file from CASC storage by path. Text files (no null bytes) returned as UTF-8 string; ' +
        'binary files returned as base64. Large files are truncated: text >100KB, binary >500KB. ' +
        'If truncated, response includes fullSize and hint to narrow the lookup before re-reading.',
      inputSchema: {
        type: 'object',
        properties: {
          handleId: { type: 'string', description: 'Handle ID from casc_open.' },
          filePath: { type: 'string', description: 'CASC file path, e.g. "interface/addons/blizzard_uiparent/mainline/uiparent.lua". Use casc_find to discover candidates, then read the exact path.' }
        },
        required: ['handleId', 'filePath']
      },
      annotations: {
        readOnlyHint: true,
        destructiveHint: false,
        idempotentHint: true,
        openWorldHint: true,
        title: 'Read file from CASC storage'
      }
    },
    {
      name: 'casc_close',
      description:
        'Close CASC storage handle and free memory. Call when done with a handle, ' +
        'or rely on 10-minute auto-expiry.',
      inputSchema: {
        type: 'object',
        properties: {
          handleId: { type: 'string', description: 'Handle ID from casc_open.' }
        },
        required: ['handleId']
      },
      annotations: {
        readOnlyHint: false,
        destructiveHint: true,
        idempotentHint: true,
        openWorldHint: false,
        title: 'Close CASC storage handle'
      }
    }
  ];
}

function createMcpServer(options = {}) {
  const openStorage = options.openStorage || core.openStorage;
  const findFiles = options.findFiles || core.findFiles;
  const handleTtlMs = options.handleTtlMs || HANDLE_TTL_MS;
  const handles = new Map();
  const server = new Server(
    { name: 'wow-casc', version: '1.4.0' },
    { capabilities: { tools: {} } }
  );

  function refreshTtl(handleId) {
    const entry = handles.get(handleId);
    if (!entry) return;
    clearTimeout(entry.timer);
    entry.timer = setTimeout(() => {
      try { entry.session.close(); } catch (_) {}
      handles.delete(handleId);
    }, handleTtlMs);
  }

  function requireHandle(handleId) {
    const entry = handles.get(handleId);
    if (!entry) {
      throw new Error(
        `Unknown handleId: ${handleId}. The handle may have expired (TTL: 10 min). Call casc_open first to create a new handle.`
      );
    }
    refreshTtl(handleId);
    return entry;
  }

  server.setRequestHandler(ListToolsRequestSchema, async () => ({ tools: getToolDefinitions() }));

  server.setRequestHandler(CallToolRequestSchema, async request => {
    const { name, arguments: args = {} } = request.params;
    try {
      if (name === 'casc_open') {
        let session;
        try {
          session = await openStorage(args.storagePath);
        } catch (error) {
          throw error.cause || error;
        }
        const handleId = randomUUID();
        handles.set(handleId, { session, timer: null });
        refreshTtl(handleId);
        return {
          content: [{ type: 'text', text: JSON.stringify({
            handleId,
            localFileCount: session.info.localFileCount,
            codeName: session.info.codeName,
            buildNumber: session.info.buildNumber,
            ttlMinutes: 10,
            listfile: 'auto-downloaded from wowdev/wow-listfile on first casc_find',
            hint: 'Use this handleId with casc_find and casc_read. Call casc_close when done, or handle auto-expires.'
          }) }]
        };
      }

      if (name === 'casc_find') {
        const entry = requireHandle(args.handleId);
        const result = await core.withTimeout(
          findFiles(entry.session, args),
          core.FIND_TIMEOUT_MS,
          'casc_find'
        );
        return { content: [{ type: 'text', text: JSON.stringify(result) }] };
      }

      if (name === 'casc_read') {
        const entry = requireHandle(args.handleId);
        let result;
        try {
          result = await entry.session.read(args.filePath);
        } catch (error) {
          const reason = error.cause ? error.cause.message : error.message;
          throw new Error(
            `Cannot open file: ${args.filePath}. ` +
            'File may not exist in this CASC build. casc_find returns listfile candidates only; ' +
            `use branch/flavor filters or verify=true to narrow candidates, then read the exact path. Error: ${reason}`,
            { cause: error }
          );
        }

        if (result.encoding === 'utf8') {
          const truncated = result.buffer.length > MAX_TEXT_BYTES;
          let text = result.buffer.toString('utf8');
          if (truncated) text = text.slice(0, MAX_TEXT_BYTES);
          const payload = { path: args.filePath, size: result.size, encoding: 'utf8', text };
          if (truncated) {
            payload.truncated = true;
            payload.fullSize = result.size;
            payload.hint =
              `File truncated (${result.size} bytes total, showing first ${MAX_TEXT_BYTES} bytes). ` +
              'This is a text file. Use Grep on cached data instead of re-reading, or request specific sections.';
          }
          return { content: [{ type: 'text', text: JSON.stringify(payload) }] };
        }

        const base64 = result.buffer.toString('base64');
        const truncated = result.buffer.length > MAX_BINARY_BYTES;
        const payload = { path: args.filePath, size: result.size, encoding: 'base64' };
        if (truncated) {
          payload.data = base64.slice(0, Math.floor(MAX_BINARY_BYTES * 4 / 3));
          payload.truncated = true;
          payload.fullSize = result.size;
          payload.hint =
            `Binary file truncated (${result.size} bytes total). ` +
            'For large binary files, consider if you really need the full content.';
        } else {
          payload.data = base64;
        }
        return { content: [{ type: 'text', text: JSON.stringify(payload) }] };
      }

      if (name === 'casc_close') {
        const entry = handles.get(args.handleId);
        if (!entry) {
          return {
            content: [{ type: 'text', text: JSON.stringify({
              closed: false,
              note: `Handle ${args.handleId} not found. It may have already expired or been closed.`
            }) }]
          };
        }
        clearTimeout(entry.timer);
        try {
          entry.session.close();
        } finally {
          handles.delete(args.handleId);
        }
        return {
          content: [{ type: 'text', text: JSON.stringify({ closed: true, handleId: args.handleId }) }]
        };
      }

      throw new Error(
        `Unknown tool: ${name}. Available tools: casc_open, casc_find, casc_read, casc_close.`
      );
    } catch (error) {
      return { content: [{ type: 'text', text: `Error: ${error.message}` }], isError: true };
    }
  });

  return server;
}

async function main() {
  const server = createMcpServer();
  const transport = new StdioServerTransport();
  await server.connect(transport);
}

if (require.main === module) {
  main().catch(error => {
    process.stderr.write(`Fatal: ${error.message}\n`);
    process.exit(1);
  });
}

module.exports = {
  HANDLE_TTL_MS,
  MAX_BINARY_BYTES,
  MAX_TEXT_BYTES,
  createMcpServer,
  getToolDefinitions,
  main
};
