import { defineConfig } from 'vite';

export default defineConfig({
  build: { assetsInlineLimit: 0, outDir: '../internal/web/dist', emptyOutDir: true },
  server: {
    host: '127.0.0.1', port: 5173, strictPort: true,
    cors: false,
    proxy: {
      '/api': {
        target: 'http://127.0.0.1:' + (process.env.TYPEPORT_PORT || '3847'),
        // Go checks the browser's original Host and Origin together.
        changeOrigin: false,
      },
    },
  },
});
