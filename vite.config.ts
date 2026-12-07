import { defineConfig, type Plugin } from 'vite';
import react from '@vitejs/plugin-react';
import path from 'path';
import { queryOverpass, validOsmBounds } from './src/osm/overpassClient';

function osmImport(): Plugin {
  const install = (server: { middlewares: import('vite').Connect.Server }) => {
    server.middlewares.use('/api/osm', async (req, res) => {
      const params = new URL(req.url ?? '/', 'http://localhost').searchParams;
      const read = (key: string) => Number(params.get(key) ?? NaN);
      const bbox = { south: read('south'), west: read('west'), north: read('north'), east: read('east') };
      res.setHeader('Content-Type', 'application/json; charset=utf-8');
      if (req.method !== 'GET' || !validOsmBounds(bbox)) {
        res.statusCode = req.method === 'GET' ? 400 : 405;
        res.end(JSON.stringify({ error: 'Select an area up to 5 km wide and tall within the map bounds.' }));
        return;
      }

      const controller = new AbortController();
      res.once('close', () => controller.abort());
      try {
        res.end(JSON.stringify(await queryOverpass(bbox, { signal: controller.signal })));
      } catch (error) {
        if (controller.signal.aborted) return;
        res.statusCode = 502;
        res.end(JSON.stringify({ error: error instanceof Error ? error.message : 'Import failed' }));
      }
    });
  };
  return { name: 'urbanthat-osm', configureServer: install, configurePreviewServer: install };
}

export default defineConfig({
  plugins: [react(), osmImport()],
  resolve: {
    alias: {
      '@': path.resolve(__dirname, './src'),
    },
  },
  base: './',
  server: {
    port: 5173,
    strictPort: true,
  },
  build: {
    outDir: 'dist',
    emptyOutDir: true,
  },
});
