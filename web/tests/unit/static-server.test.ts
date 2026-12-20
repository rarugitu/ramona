import assert from 'node:assert/strict';
import { chmodSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { test } from 'node:test';

import { startStaticServer } from '../../scripts/lib/static-server.ts';

test('a file that cannot be opened ends its own request and not the server', { skip: process.getuid?.() === 0 && 'root opens every file' }, async () => {
  const root = mkdtempSync(path.join(os.tmpdir(), 'ramona-server-'));
  const server = await startStaticServer({ root });
  try {
    // It is there when the server looks and cannot be opened a moment later, like a file that is deleted in between.
    writeFileSync(path.join(root, 'closed.txt'), 'closed');
    chmodSync(path.join(root, 'closed.txt'), 0);
    writeFileSync(path.join(root, 'open.txt'), 'open');
    await assert.rejects(fetch(`${server.url}closed.txt`).then((response) => response.text()));
    const next = await fetch(`${server.url}open.txt`);
    assert.equal(next.status, 200);
    assert.equal(await next.text(), 'open');
  } finally {
    await server.close();
    rmSync(root, { recursive: true, force: true });
  }
});
