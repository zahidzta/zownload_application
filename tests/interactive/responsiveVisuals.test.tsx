// SPDX-License-Identifier: GPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 zahidzta

import { existsSync, readdirSync, readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { render, screen, waitFor } from '@testing-library/react'
import { expect, test } from 'vitest'
import type { ErrorNotification, HistoryEntry, QueueItem } from '../../shared/contract'
import { AppView } from '../../src/App'
import { HistoryCard } from '../../src/components/HistoryCard'
import { NotificationCard } from '../../src/components/NotificationCard'
import { PlaylistPreview } from '../../src/components/PlaylistPreview'
import { QueueCard } from '../../src/components/QueueCard'
import { SinglePreview } from '../../src/components/SinglePreview'
import type { Locale } from '../../src/i18n'
import { createDownloadFlowStore } from '../../src/state/downloadFlow'
import { offlineAnalysisScenarios } from '../../src/transport/fixtures'
import { createSimulatorTransport } from '../../src/transport/simulator'

function assertInteractiveHitTargets(container: HTMLElement) {
  const interactive = container.querySelectorAll<HTMLElement>(
    'button, a[href], select, input:not([type="checkbox"]):not([type="radio"])',
  )
  expect(interactive.length).toBeGreaterThan(0)
  for (const el of interactive) {
    const cls = el.className
    const hasTouchTargetHeight =
      /\bmin-h-11\b/.test(cls) || /\bh-11\b/.test(cls) || /\bmin-h-12\b/.test(cls) || /\bmin-h-14\b/.test(cls)
    expect(hasTouchTargetHeight, `Expected >=44px touch target class on ${el.tagName}: ${cls}`).toBe(true)

    const accessibleName =
      el.getAttribute('aria-label')?.trim() ||
      el.textContent?.trim() ||
      (el instanceof HTMLInputElement ? (el.labels?.[0]?.textContent?.trim() ?? el.placeholder) : '') ||
      (el instanceof HTMLSelectElement ? (el.labels?.[0]?.textContent?.trim() ?? '') : '')
    expect(accessibleName, `Expected non-empty accessible name on ${el.tagName}`).toBeTruthy()
  }

  for (const checkboxOrRadio of container.querySelectorAll<HTMLInputElement>('input[type="checkbox"], input[type="radio"]')) {
    const label = checkboxOrRadio.closest('label')
    expect(label, 'Checkbox/radio must be wrapped in an accessible label').toBeTruthy()
    expect(/\bmin-h-11\b/.test(label!.className), `Expected min-h-11 hit area on label: ${label!.className}`).toBe(true)
    expect(label!.textContent?.trim()).toBeTruthy()
  }
}

test('all screens and cards expose >=44px hit-target classes, accessible names, and wrap guards in en and es', async () => {
  const locales: Locale[] = ['en', 'es']
  const singleResult = offlineAnalysisScenarios.single.result
  const playlistResult = offlineAnalysisScenarios.playlist.result
  const queueItems: QueueItem[] = [
    {
      id: 'q-1',
      request: {
        url: 'https://example.com/very/long/video/url/that/must/wrap/cleanly/without/overflow',
        format: 'mp3',
        quality: { type: 'audio', bitrate: 320 },
        isPlaylist: false,
      },
      title: 'A very long downloadable media title to verify responsive wrapping across desktop and mobile',
      thumbnail: null,
      status: 'downloading',
      progress: { kind: 'single', percent: 48 },
      error: null,
    },
  ]
  const historyEntries: HistoryEntry[] = [
    {
      id: 1,
      request: {
        url: 'https://example.com/history-item',
        format: 'mp4',
        quality: { type: 'max' },
        isPlaylist: true,
      },
      title: 'Official Blender Open Movies — Responsive Long Title Check',
    },
  ]
  const notifications: ErrorNotification[] = [
    {
      id: 'n-1',
      title: 'Notification Title',
      error: { code: 'no_internet', detail: 'offline' },
    },
  ]

  for (const locale of locales) {
    const store = createDownloadFlowStore(createSimulatorTransport())
    const mainView = render(
      <AppView
        locale={locale}
        page="main"
        flowStore={store}
        onBack={() => {}}
        onOpenSettings={() => {}}
        onToggleLocale={() => {}}
      />,
    )
    await waitFor(() => expect(store.getState().settings).not.toBeNull())
    assertInteractiveHitTargets(mainView.container)
    mainView.unmount()

    const settingsView = render(
      <AppView
        locale={locale}
        page="settings"
        flowStore={store}
        onBack={() => {}}
        onOpenSettings={() => {}}
        onToggleLocale={() => {}}
      />,
    )
    await waitFor(() => expect(screen.getByRole('link', { name: 'zahidzta' })).toBeTruthy())
    assertInteractiveHitTargets(settingsView.container)
    expect(settingsView.container.innerHTML).toContain('break-all')
    expect(settingsView.container.innerHTML).toContain('flex-wrap')
    settingsView.unmount()

    const singleView = render(<SinglePreview locale={locale} result={singleResult} flowStore={store} />)
    assertInteractiveHitTargets(singleView.container)
    expect(singleView.container.innerHTML).toContain('min-w-0')
    expect(singleView.container.innerHTML).toContain('wrap-break-word')
    singleView.unmount()

    const playlistView = render(<PlaylistPreview locale={locale} result={playlistResult} flowStore={store} />)
    assertInteractiveHitTargets(playlistView.container)
    expect(playlistView.container.innerHTML).toContain('min-w-0')
    playlistView.unmount()

    const queueView = render(
      <QueueCard locale={locale} items={queueItems} onPause={() => {}} onResume={() => {}} onCancel={() => {}} />,
    )
    assertInteractiveHitTargets(queueView.container)
    queueView.unmount()

    const historyView = render(
      <HistoryCard locale={locale} entries={historyEntries} onRedownload={() => {}} onDelete={() => {}} onClear={() => {}} />,
    )
    assertInteractiveHitTargets(historyView.container)
    historyView.unmount()

    const notificationView = render(
      <NotificationCard locale={locale} notifications={notifications} onDismiss={() => {}} />,
    )
    assertInteractiveHitTargets(notificationView.container)
    notificationView.unmount()
  }
})

test('design reference screenshots stay in docs/design and never enter src/assets or public', () => {
  const root = process.cwd()
  const readme = readFileSync(resolve(root, 'docs/design/README.md'), 'utf8')
  const matches = [...readme.matchAll(/`((?:desktop|mobile)\/[a-z0-9-]+\.png)`/g)]
  expect(matches).toHaveLength(9)
  for (const match of matches) {
    expect(existsSync(resolve(root, 'docs/design', match[1]))).toBe(true)
  }

  const srcAssets = readdirSync(resolve(root, 'src/assets'))
  expect(srcAssets).toEqual(['zownload-icon.png'])
  expect(existsSync(resolve(root, 'public/zownload-icon.png'))).toBe(false)
})

test('desktop window opens at desktop width (>=800px) and desktop side-by-side breakpoint starts at 800px without shrinking rem', () => {
  const root = process.cwd()
  const tauriConf = JSON.parse(readFileSync(resolve(root, 'src-tauri/tauri.conf.json'), 'utf8')) as {
    app: { windows: Array<{ width: number; height: number }> }
  }
  expect(tauriConf.app.windows[0].width).toBeGreaterThanOrEqual(800)
  expect(tauriConf.app.windows[0].height).toBeGreaterThan(0)

  const css = readFileSync(resolve(root, 'src/styles.css'), 'utf8')
  expect(css).toMatch(/--breakpoint-lg:\s*50rem\s*;/)

  const rootBlock = /:root\s*\{([^}]*)\}/.exec(css)?.[1] ?? ''
  expect(rootBlock).not.toMatch(/font-size\s*:/)

  const bodyBlock = /body\s*\{([^}]*)\}/.exec(css)?.[1] ?? ''
  expect(bodyBlock).toMatch(/font-size\s*:\s*var\(--text-body\)\s*;/)
})
