// SPDX-License-Identifier: GPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 zahidzta

import { readFileSync } from 'node:fs'
import { defineConfig } from 'vitest/config'

const tauriConfig = JSON.parse(
  readFileSync(new URL('./src-tauri/tauri.conf.json', import.meta.url), 'utf8'),
) as { version?: string }

export default defineConfig({
  define: {
    __APP_VERSION__: JSON.stringify(tauriConfig.version ?? '0.0.4'),
  },
  test: {
    environment: 'jsdom',
    // Running these DOM-heavy files together can exceed the per-test timeout on Windows.
    fileParallelism: false,
    include: ['tests/interactive/**/*.test.ts', 'tests/interactive/**/*.test.tsx'],
    setupFiles: ['tests/interactive/setup.ts'],
  },
})
