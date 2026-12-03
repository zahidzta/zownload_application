// SPDX-License-Identifier: GPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 zahidzta

import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { act, render, screen, waitFor, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { afterEach, expect, test } from 'vitest'
import type { QueueItem } from '../../shared/contract'
import App, { AppView } from '../../src/App'
import { QueueCard } from '../../src/components/QueueCard'
import { createDownloadFlowStore } from '../../src/state/downloadFlow'
import { useShellStore } from '../../src/state/shell'
import { analysisUrls } from '../../src/transport/fixtures'
import { createManualSimulatorClock, createSimulatorTransport } from '../../src/transport/simulator'

function relativeLuminance(hex: string): number {
  const normalized = hex.trim().replace('#', '')
  if (!/^[0-9a-fA-F]{6}$/.test(normalized)) {
    throw new Error(`Expected 6-digit hex color, received "${hex}"`)
  }
  const channels = [0, 2, 4].map((offset) => {
    const channel = parseInt(normalized.slice(offset, offset + 2), 16) / 255
    return channel <= 0.03928 ? channel / 12.92 : ((channel + 0.055) / 1.055) ** 2.4
  })
  return 0.2126 * channels[0] + 0.7152 * channels[1] + 0.0722 * channels[2]
}

function contrastRatio(foreground: string, background: string): number {
  const lumA = relativeLuminance(foreground)
  const lumB = relativeLuminance(background)
  const lighter = Math.max(lumA, lumB)
  const darker = Math.min(lumA, lumB)
  return (lighter + 0.05) / (darker + 0.05)
}

function readColorTokens(): Record<string, string> {
  const cssPath = resolve(process.cwd(), 'src/styles.css')
  const css = readFileSync(cssPath, 'utf8')
  const tokens: Record<string, string> = {}
  for (const match of css.matchAll(/--(color-[a-z0-9-]+)\s*:\s*(#[0-9a-fA-F]{6})\s*;/g)) {
    tokens[match[1]] = match[2].toLowerCase()
  }
  return tokens
}

afterEach(() => {
  useShellStore.setState({ locale: 'en', page: 'main' })
  document.documentElement.lang = 'en'
})

test('CSS color tokens satisfy WCAG AA contrast ratios and reduced-motion rules', () => {
  const css = readFileSync(resolve(process.cwd(), 'src/styles.css'), 'utf8')
  const tokens = readColorTokens()

  expect(tokens['color-text-muted']).toBeDefined()
  expect(tokens['color-text-muted']).not.toBe('#737373')

  const normalTextPairs: Array<[string, string]> = [
    [tokens['color-text-strong'], tokens['color-canvas']],
    [tokens['color-text'], tokens['color-canvas']],
    [tokens['color-text-muted'], tokens['color-canvas']],
    [tokens['color-accent-text'], tokens['color-canvas']],
    [tokens['color-danger'], tokens['color-canvas']],
    [tokens['color-text-strong'], tokens['color-card']],
    [tokens['color-text'], tokens['color-card']],
    [tokens['color-text-muted'], tokens['color-card']],
    [tokens['color-text-strong'], tokens['color-field']],
    [tokens['color-text'], tokens['color-field']],
    [tokens['color-text-muted'], tokens['color-field']],
    [tokens['color-accent-text'], tokens['color-field']],
    [tokens['color-danger'], tokens['color-field']],
    [tokens['color-accent-text'], tokens['color-selection']],
    [tokens['color-text-strong'], tokens['color-border']],
    ['#ffffff', tokens['color-primary']],
    [tokens['color-primary-disabled-text'], tokens['color-primary-disabled']],
  ]
  for (const [fg, bg] of normalTextPairs) {
    expect(contrastRatio(fg, bg)).toBeGreaterThanOrEqual(4.5)
  }

  const uiComponentPairs: Array<[string, string]> = [
    [tokens['color-focus'], tokens['color-canvas']],
    [tokens['color-focus'], tokens['color-field']],
    [tokens['color-selection-border'], tokens['color-canvas']],
    [tokens['color-selection-border'], tokens['color-selection']],
    [tokens['color-primary'], tokens['color-canvas']],
    [tokens['color-progress-end'], tokens['color-canvas']],
  ]
  for (const [fg, bg] of uiComponentPairs) {
    expect(contrastRatio(fg, bg)).toBeGreaterThanOrEqual(3.0)
  }

  expect(css).toMatch(/@media\s*\(\s*prefers-reduced-motion\s*:\s*reduce\s*\)/)
  expect(css).toContain('animation-duration')
  expect(css).toContain('transition-duration')
  expect(css).toMatch(/:where\([^)]*\[tabindex\][^)]*\):focus-visible/)
})

test('landmarks, heading hierarchy, and html lang remain valid across en and es', async () => {
  const user = userEvent.setup()
  render(<App />)

  expect(document.documentElement.lang).toBe('en')
  expect(screen.getAllByRole('banner')).toHaveLength(1)
  const main = screen.getByRole('main')
  expect(within(main).getByRole('heading', { level: 1, name: 'Download' })).toBeTruthy()
  const mainH2s = within(main).getAllByRole('heading', { level: 2 })
  expect(mainH2s.map((heading) => heading.textContent)).toEqual(['Download', 'Queue', 'History'])

  await user.click(screen.getByRole('button', { name: 'Switch to Spanish' }))
  expect(document.documentElement.lang).toBe('es')
  expect(within(screen.getByRole('main')).getByRole('heading', { level: 1, name: 'Descargar' })).toBeTruthy()

  await user.click(screen.getByRole('button', { name: 'Configuración' }))
  const settingsMain = screen.getByRole('main')
  expect(within(settingsMain).getByRole('heading', { level: 1, name: 'Configuración' })).toBeTruthy()
  expect(within(settingsMain).getByRole('heading', { level: 2, name: 'Configuración' })).toBeTruthy()
  expect(within(settingsMain).getAllByRole('heading', { level: 3 }).length).toBeGreaterThanOrEqual(4)
})

test('Escape closes Settings and Download preview while restoring focus to the originating control', async () => {
  const user = userEvent.setup()
  const flowStore = createDownloadFlowStore(createSimulatorTransport())
  function Harness() {
    const page = useShellStore((state) => state.page)
    const locale = useShellStore((state) => state.locale)
    return (
      <AppView
        locale={locale}
        page={page}
        flowStore={flowStore}
        onBack={() => useShellStore.getState().closeSettings()}
        onOpenSettings={() => useShellStore.getState().openSettings()}
        onToggleLocale={() => useShellStore.getState().toggleLocale()}
      />
    )
  }
  render(<Harness />)

  // Open Settings, verify Back receives focus, and Escape returns focus to Settings trigger.
  const settingsButton = screen.getByRole('button', { name: 'Settings' })
  await user.click(settingsButton)
  expect(document.activeElement).toBe(screen.getByRole('button', { name: 'Back to downloads' }))
  await user.keyboard('{Escape}')
  await waitFor(() => expect(useShellStore.getState().page).toBe('main'))
  expect(document.activeElement).toBe(settingsButton)

  // Verify Tab order across the main Input form without focus traps.
  const urlInput = screen.getByRole('textbox', { name: 'Enter URL' })
  urlInput.focus()
  await user.tab()
  expect(document.activeElement).toBe(screen.getByRole('radio', { name: 'MP3 (Audio)' }))
  await user.tab()
  expect(document.activeElement).toBe(screen.getByRole('button', { name: 'Convert' }))

  // Enter Single preview, press Escape, and confirm focus returns to the URL input.
  await user.type(urlInput, analysisUrls.single)
  await user.click(screen.getByRole('button', { name: 'Convert' }))
  await waitFor(() => expect(flowStore.getState().step).toBe('download'))
  await user.keyboard('{Escape}')
  await waitFor(() => expect(flowStore.getState().step).toBe('input'))
  expect(document.activeElement).toBe(screen.getByRole('textbox', { name: 'Enter URL' }))

  // Enter Playlist preview, click Back, and confirm focus returns to the URL input.
  await user.click(screen.getByRole('button', { name: 'Clear URL' }))
  await user.type(screen.getByRole('textbox', { name: 'Enter URL' }), analysisUrls.playlist)
  await user.click(screen.getByRole('button', { name: 'Convert' }))
  await waitFor(() => expect(flowStore.getState().result?.kind).toBe('playlist'))
  await user.click(screen.getByRole('button', { name: 'Back' }))
  await waitFor(() => expect(flowStore.getState().step).toBe('input'))
  expect(document.activeElement).toBe(screen.getByRole('textbox', { name: 'Enter URL' }))
})

test('QueueCard updates progressbars without noisy aria-live announcements on every tick', async () => {
  const clock = createManualSimulatorClock()
  const transport = createSimulatorTransport({ clock })
  const flowStore = createDownloadFlowStore(transport)

  render(
    <AppView
      locale="en"
      page="main"
      onBack={() => {}}
      onOpenSettings={() => {}}
      onToggleLocale={() => {}}
      flowStore={flowStore}
    />,
  )
  await waitFor(() => expect(flowStore.getState().settings).not.toBeNull())

  await transport.call('enqueue_download', {
    request: {
      url: analysisUrls.single,
      format: 'mp3',
      quality: { type: 'audio', bitrate: 128 },
      isPlaylist: false,
    },
  })
  act(() => clock.advanceBy(2000))

  const queueRegion = screen.getByRole('region', { name: 'Queue' })
  const progressbar = within(queueRegion).getByRole('progressbar')
  expect(progressbar.getAttribute('aria-valuemin')).toBe('0')
  expect(progressbar.getAttribute('aria-valuemax')).toBe('100')
  expect(progressbar.getAttribute('aria-valuenow')).toBe('25')
  expect(queueRegion.querySelectorAll('[aria-live], [role="status"], [role="alert"]')).toHaveLength(0)

  const playlistItem: QueueItem = {
    id: 'pl-live-check',
    request: { url: analysisUrls.playlist, format: 'mp4', quality: { type: 'max' }, isPlaylist: true },
    title: 'Playlist Item',
    thumbnail: null,
    status: 'downloading',
    progress: { kind: 'playlist', done: 1, failed: 0, total: 5, currentTitle: 'Track 2', currentPercent: 40 },
    error: null,
  }
  const { container } = render(<QueueCard locale="en" items={[playlistItem]} />)
  expect(container.querySelectorAll('[aria-live], [role="status"], [role="alert"]')).toHaveLength(0)
})
