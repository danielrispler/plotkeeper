// A static server for a built playable: what the site's host does, and no more.
import { existsSync, readFileSync, statSync } from "node:fs";
import { createServer } from "node:http";
import { extname, join } from "node:path";
import { gzipSync } from "node:zlib";

const types = { ".html": "text/html", ".css": "text/css", ".js": "text/javascript", ".mjs": "text/javascript", ".json": "application/json", ".svg": "image/svg+xml", ".png": "image/png", ".webp": "image/webp" };

/** Serves `folder`, compressed, and `pages`, a path's HTML each. Gives its origin. */
export async function serve(folder, pages = {}) {
  const server = createServer(({ url }, reply) => {
    const { pathname } = new URL(url, "http://demo");
    const path = join(folder, pathname.endsWith("/") ? `${pathname}index.html` : pathname);
    const page = pages[pathname];
    if (page === undefined && !(existsSync(path) && statSync(path).isFile())) return reply.writeHead(404).end();
    reply.writeHead(200, { "Content-Type": page === undefined ? (types[extname(path)] ?? "application/octet-stream") : "text/html", "Content-Encoding": "gzip" }).end(gzipSync(page ?? readFileSync(path)));
  });
  await new Promise((done) => server.listen(0, "127.0.0.1", done));
  return { origin: `http://127.0.0.1:${server.address().port}`, close: () => server.close() };
}
