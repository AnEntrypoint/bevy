const path = process.env.PLAYWRIGHT_CORE || '/data/cache/npm-global/lib/node_modules/rea-agents/node_modules/playwright-core';
try { const m = require(path); if (typeof m.chromium?.connectOverCDP !== 'function') { console.error('NO_CONNECT'); process.exit(1); } console.log('PLAYWRIGHT_OK', path); }
catch (e) { console.error('PLAYWRIGHT_MISSING', e.message); process.exit(1); }
