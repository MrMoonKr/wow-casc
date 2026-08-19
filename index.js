'use strict';

require('./mcp/server').main().catch(error => {
  process.stderr.write(`Fatal: ${error.message}\n`);
  process.exit(1);
});
