import {fileURLToPath, URL} from 'node:url'

import {defineConfig} from 'vite'
import vue from '@vitejs/plugin-vue'
import vueJsx from '@vitejs/plugin-vue-jsx'
import vueDevTools from 'vite-plugin-vue-devtools'

// https://vite.dev/config/
export default defineConfig({
    plugins: [
        vue(),
        vueJsx(),
        vueDevTools({
            launchEditor: 'webstorm'
        }),
    ],
  resolve: {
    alias: {
        '@': fileURLToPath(new URL('./src', import.meta.url))
    },
  },
  build: {
    rollupOptions: {
      output: {
        // 拆分图表与第三方依赖，避免单个 chunk 过大并提升浏览器缓存命中。
        manualChunks(id) {
          if (id.includes('node_modules/zrender')) {
            return 'zrender'
          }
          if (id.includes('node_modules/echarts')) {
            return 'echarts'
          }
          if (id.includes('node_modules')) return 'vendor'
        },
      },
    },
  },
  server: {
    // 监听 0.0.0.0，允许局域网设备通过 IP 访问 dev server。
    host: true,
    // Vite 7 默认拦截非 localhost 的 Host，放行局域网 IP 与本机名。
    allowedHosts: ['localhost'],
    proxy: {
      '/api': {
        target: 'http://127.0.0.1:8080',
        changeOrigin: true,
      },
    },
  },
})
