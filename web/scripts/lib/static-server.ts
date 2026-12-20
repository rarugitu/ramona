// A small static file server, written for this project: for `npm run dev`
// and for the browser tests.
//
// It behaves like a plain static host such as GitHub Pages: it serves files,
// answers a folder with its `index.html`, redirects a folder address without
// its closing slash, and sets no header that a static host would not set.
// The site can be mounted under a path (`base`), to check that the build
// works in a sub-folder (constraint A2 in docs/PRD.md, section 9).

import { createReadStream, promises as fs } from 'node:fs';
import http from 'node:http';
import type { AddressInfo } from 'node:net';
import path from 'node:path';

import { contentTypeFor } from '../../src/shared/build-manifest.ts';

export interface StaticServerOptions {
  /** The folder to serve. */
  root: string;
  /** The path the folder is mounted under, such as `/` or `/sub/folder/`. */
  base?: string;
  /** 0 picks a free port. */
  port?: number;
  host?: string;
}

export interface StaticServer {
  /** The address of the mounted folder, ending in `/`. */
  url: string;
  port: number;
  /** Serves another folder from now on: the tests use it to publish a new version. */
  setRoot(root: string): void;
  close(): Promise<void>;
}

function normaliseBase(base: string): string {
  let result = base.startsWith('/') ? base : `/${base}`;
  if (!result.endsWith('/')) result += '/';
  return result;
}

export async function startStaticServer(options: StaticServerOptions): Promise<StaticServer> {
  let root = path.resolve(options.root);
  const base = normaliseBase(options.base ?? '/');
  const host = options.host ?? '127.0.0.1';

  const server = http.createServer((request, response) => {
    void handle(request, response).catch(() => {
      if (!response.headersSent) response.writeHead(500, { 'Content-Type': 'text/plain; charset=utf-8' });
      response.end('Server error');
    });
  });

  const send = (response: http.ServerResponse, status: number, text: string, headers: http.OutgoingHttpHeaders = {}): void => {
    response.writeHead(status, { 'Content-Type': 'text/plain; charset=utf-8', ...headers });
    response.end(text);
  };

  async function handle(request: http.IncomingMessage, response: http.ServerResponse): Promise<void> {
    if (request.method !== 'GET' && request.method !== 'HEAD') {
      send(response, 405, 'Method not allowed', { Allow: 'GET, HEAD' });
      return;
    }
    const url = new URL(request.url ?? '/', 'http://localhost');
    let pathname: string;
    try {
      pathname = decodeURIComponent(url.pathname);
    } catch {
      send(response, 400, 'Bad request');
      return;
    }
    if (pathname === base.slice(0, -1)) {
      response.writeHead(301, { Location: base + url.search });
      response.end();
      return;
    }
    if (!pathname.startsWith(base)) {
      send(response, 404, 'Not found');
      return;
    }

    const relative = pathname.slice(base.length);
    const file = path.resolve(root, relative);
    // Nothing outside the served folder is ever read.
    if (file !== root && !file.startsWith(root + path.sep)) {
      send(response, 404, 'Not found');
      return;
    }

    let target = file;
    let stats = await fs.stat(target).catch(() => null);
    if (stats?.isDirectory()) {
      if (!pathname.endsWith('/')) {
        response.writeHead(301, { Location: `${url.pathname}/${url.search}` });
        response.end();
        return;
      }
      target = path.join(target, 'index.html');
      stats = await fs.stat(target).catch(() => null);
    }
    if (stats === null || !stats.isFile()) {
      send(response, 404, 'Not found');
      return;
    }

    response.writeHead(200, {
      'Content-Type': contentTypeFor(target),
      'Content-Length': stats.size,
      'Last-Modified': stats.mtime.toUTCString(),
      // GitHub Pages lets browsers keep every file for ten minutes. The app
      // has to cope with that, so the tests run under the same rule.
      'Cache-Control': 'max-age=600',
    });
    if (request.method === 'HEAD') {
      response.end();
      return;
    }
    // The file may be gone by now, when a build or a test replaces the folder:
    // that ends this request, and the server goes on.
    createReadStream(target)
      .on('error', () => response.destroy())
      .pipe(response);
  }

  await new Promise<void>((resolve, reject) => {
    server.once('error', reject);
    server.listen(options.port ?? 0, host, resolve);
  });
  const port = (server.address() as AddressInfo).port;
  const shownHost = host === '0.0.0.0' || host === '::' ? 'localhost' : host;

  return {
    url: `http://${shownHost}:${port}${base}`,
    port,
    setRoot(next: string): void {
      root = path.resolve(next);
    },
    close: () =>
      new Promise((resolve) => {
        server.closeAllConnections();
        server.close(() => resolve());
      }),
  };
}
