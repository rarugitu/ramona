// Serves the built site for local use: `npm run serve`, or `npm run dev` to
// build first.
//
//   node scripts/serve.ts [--port 4173] [--host 127.0.0.1] [--base /]
//
// `--host 0.0.0.0` makes the server reachable from outside this machine or
// container. `--base /some/folder/` mounts the site under a path.

import { existsSync } from 'node:fs';
import path from 'node:path';
import { parseArgs } from 'node:util';

import { startStaticServer } from './lib/static-server.ts';

const { values } = parseArgs({
  options: {
    port: { type: 'string', default: '4173' },
    host: { type: 'string', default: '127.0.0.1' },
    base: { type: 'string', default: '/' },
  },
});

const root = path.resolve(import.meta.dirname, '..', 'dist');
if (!existsSync(path.join(root, 'index.html'))) {
  console.error('There is no build yet. Run "npm run build" first.');
  process.exit(1);
}

const server = await startStaticServer({
  root,
  port: Number(values.port),
  host: values.host,
  base: values.base,
});
console.log(`Serving ${root}`);
console.log(`  Project page:  ${server.url}`);
console.log(`  App:           ${server.url}app/`);
console.log(`  Storage test:  ${server.url}storage-test/`);
console.log('Press Ctrl+C to stop.');
