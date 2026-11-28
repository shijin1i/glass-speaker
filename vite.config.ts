import { defineConfig } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';

// Tauri 开发服务器固定端口，只监听本机回环地址。
export default defineConfig({
  plugins: [svelte()],
  clearScreen: false,
  // 缓存目录可用环境变量改到工程之外（磁盘空间紧张时放 D 盘）。
  cacheDir: process.env.GS_VITE_CACHE || 'node_modules/.vite',
  // 预先声明 Tauri 前端依赖，避免开发中途发现新依赖而重新优化。
  optimizeDeps: {
    include: [
      '@tauri-apps/api/core',
      '@tauri-apps/api/event',
      '@tauri-apps/api/window',
    ],
  },
  server: {
    host: '127.0.0.1',
    port: 1420,
    strictPort: true,
    watch: { ignored: ['**/src-tauri/**', '**/vendor/**'] },
  },
  build: {
    target: 'chrome120',
    outDir: 'dist',
    emptyOutDir: true,
  },
});
