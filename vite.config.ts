// SPDX-License-Identifier: GPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 zahidzta
import { createReadStream, existsSync, readFileSync } from 'node:fs'
import path from 'node:path'
import { fileURLToPath } from 'node:url'
import { defineConfig, type Plugin } from 'vite'
import react from '@vitejs/plugin-react'
import tailwindcss from '@tailwindcss/vite'

const tauriConfig = JSON.parse(
  readFileSync(new URL('./src-tauri/tauri.conf.json', import.meta.url), 'utf8'),
) as { version?: string }

const previewFixturesDir = fileURLToPath(new URL('./tests/fixtures/preview', import.meta.url))

function devPreviewFixtures(): Plugin {
  return {
    name: 'zownload-dev-preview-fixtures',
    apply: 'serve',
    configureServer(server) {
      server.middlewares.use('/fixtures', (req, res, next) => {
        const cleanPath = (req.url ?? '').split('?')[0]
        const name = path.posix.basename(cleanPath)
        if (!name || cleanPath !== `/${name}`) {
          next()
          return
        }
        const filePath = path.resolve(previewFixturesDir, name)
        if (!filePath.startsWith(previewFixturesDir + path.sep) || !existsSync(filePath)) {
          next()
          return
        }
        if (name.endsWith('.jpg')) res.setHeader('Content-Type', 'image/jpeg')
        createReadStream(filePath).pipe(res)
      })
    },
  }
}

export default defineConfig({
  plugins: [react(), tailwindcss(), devPreviewFixtures()],
  define: {
    __APP_VERSION__: JSON.stringify(tauriConfig.version ?? '0.0.4'),
  },
  // Keep Vite's dependency crawl on the app module graph; the repository also
  // contains generated HTML under work/ and src-tauri/gen/.
  optimizeDeps: {
    entries: ['src/main.tsx'],
  },
  server: {
    port: 5173,
    strictPort: true,
    // Native build outputs and synthetic fixtures are not frontend inputs.
    // Watching them stalls Vite's HTTP responses on Windows after a build.
    watch: {
      ignored: ['**/src-tauri/target/**', '**/src-tauri/gen/**', '**/work/**'],
    },
  },
})
