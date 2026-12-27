import http from 'node:http';
import { defineConfig, type Plugin } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';

const DAEMON_TARGET = process.env.LINSANGD_ADDR || '127.0.0.1:11439';

function createDaemonProxy(): Plugin {
  const middleware = (
    req: http.IncomingMessage,
    res: http.ServerResponse,
    next: () => void,
  ) => {
    if (!req.url || !req.url.startsWith('/api/')) {
      next();
      return;
    }
    const [host, portStr] = DAEMON_TARGET.split(':');
    const port = Number(portStr) || 11439;
    const targetPath = req.url.slice(4) || '/';

    const chunks: Buffer[] = [];
    req.on('data', (chunk: Buffer) => chunks.push(chunk));
    req.on('end', () => {
      const body = Buffer.concat(chunks);
      const headers: http.OutgoingHttpHeaders = {
        Host: `${host}:${port}`,
        'Content-Type': 'application/json',
        'Content-Length': body.length,
        Connection: 'close',
      };
      // Strip Origin and Sec-Fetch-Site so linsangd's anti-CSRF guard stays intact.
      const proxyReq = http.request(
        {
          hostname: host,
          port,
          path: targetPath,
          method: req.method || 'GET',
          headers,
          timeout: 30000,
        },
        (proxyRes) => {
          res.statusCode = proxyRes.statusCode || 502;
          res.setHeader(
            'Content-Type',
            proxyRes.headers['content-type'] || 'application/json',
          );
          proxyRes.pipe(res);
        },
      );
      proxyReq.on('error', () => {
        res.statusCode = 503;
        res.setHeader('Content-Type', 'application/json');
        res.end(JSON.stringify({ error: 'linsangd unreachable' }));
      });
      proxyReq.on('timeout', () => {
        proxyReq.destroy();
        if (!res.headersSent) {
          res.statusCode = 504;
          res.setHeader('Content-Type', 'application/json');
          res.end(JSON.stringify({ error: 'linsangd timeout' }));
        }
      });
      if (body.length > 0) {
        proxyReq.write(body);
      }
      proxyReq.end();
    });
  };

  return {
    name: 'linsang-daemon-proxy',
    configureServer(server) {
      server.middlewares.use(middleware);
    },
    configurePreviewServer(server) {
      server.middlewares.use(middleware);
    },
  };
}

export default defineConfig({
  plugins: [svelte(), createDaemonProxy()],
  clearScreen: false,
  server: {
    host: '127.0.0.1',
    port: 1420,
    strictPort: true,
  },
  preview: {
    host: '127.0.0.1',
    port: 1420,
    strictPort: true,
  },
  build: {
    target: 'es2022',
    minify: 'esbuild',
  },
});
