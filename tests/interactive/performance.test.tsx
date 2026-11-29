// SPDX-License-Identifier: GPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 zahidzta

import { Profiler } from 'react'
import { act, render, screen, waitFor, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { expect, test } from 'vitest'
import type { AnalyzeResult, QueueItem } from '../../shared/contract'
import { AppView } from '../../src/App'
import { ConnectedHistoryCard, ConnectedQueueCard } from '../../src/components/AppShell'
import { InputCard } from '../../src/components/InputCard'
import { PlaylistPreview } from '../../src/components/PlaylistPreview'
import { QueueCard } from '../../src/components/QueueCard'
import { createDownloadFlowStore } from '../../src/state/downloadFlow'
import { analysisUrls } from '../../src/transport/fixtures'
import { createSimulatorTransport } from '../../src/transport/simulator'
import type { AppEventMap, AppTransport } from '../../src/transport/types'

function createEventDrivenTransport(initialQueue: QueueItem[] = []) {
  const listeners = new Map<keyof AppEventMap, Set<(payload: never) => void>>()
  let currentQueue = initialQueue

  const transport: AppTransport = {
    async call(command) {
      if (command === 'get_queue') return currentQueue as never
      if (command === 'get_history') return [] as never
      if (command === 'get_error_notifications') return [] as never
      if (command === 'get_settings') {
        return { language: 'en', zipPlaylists: false, downloadDir: null } as never
      }
      if (command === 'app_update_check') {
        return {
          current: '0.0.4',
          latest: null,
          updateAvailable: false,
          checkedAt: null,
          error: null,
        } as never
      }
      throw new Error(`Unexpected command in performance test: ${String(command)}`)
    },
    async on(event, handler) {
      let set = listeners.get(event)
      if (!set) {
        set = new Set()
        listeners.set(event, set)
      }
      set.add(handler as (payload: never) => void)
      return () => {
        set?.delete(handler as (payload: never) => void)
      }
    },
  }

  function emit<K extends keyof AppEventMap>(event: K, payload: AppEventMap[K]) {
    if (event === 'queue:item-updated') {
      const updated = payload as QueueItem
      const idx = currentQueue.findIndex((item) => item.id === updated.id)
      if (idx >= 0) {
        currentQueue = [...currentQueue]
        currentQueue[idx] = updated
      } else {
        currentQueue = [...currentQueue, updated]
      }
    }
    const set = listeners.get(event)
    if (!set) return
    for (const handler of [...set]) {
      ;(handler as (value: AppEventMap[K]) => void)(payload)
    }
  }

  return { transport, emit }
}

function makeQueueItem(index: number, percent = 0): QueueItem {
  return {
    id: `item-${index}`,
    request: {
      url: `https://example.com/v/${index}`,
      format: 'mp3',
      quality: { type: 'audio', bitrate: 128 },
      isPlaylist: false,
    },
    title: `Queue Track ${index}`,
    thumbnail: null,
    status: index === 0 ? 'downloading' : 'queued',
    progress: { kind: 'single', percent },
    error: null,
  }
}

test('rapid queue progress bursts isolate InputCard and HistoryCard from re-renders', async () => {
  const initialItem = makeQueueItem(0, 0)
  const { transport, emit } = createEventDrivenTransport([initialItem])
  const flowStore = createDownloadFlowStore(transport)

  let inputRenders = 0
  let historyRenders = 0
  let queueRenders = 0

  const disconnect = flowStore.getState().connectActivity()
  const firstView = render(
    <>
      <Profiler id="IsolatedInput" onRender={() => { inputRenders++ }}>
        <InputCard locale="en" flowStore={flowStore} />
      </Profiler>
      <Profiler id="IsolatedHistory" onRender={() => { historyRenders++ }}>
        <ConnectedHistoryCard locale="en" flowStore={flowStore} />
      </Profiler>
      <Profiler id="IsolatedQueue" onRender={() => { queueRenders++ }}>
        <ConnectedQueueCard locale="en" flowStore={flowStore} />
      </Profiler>
    </>,
  )
  try {
    await waitFor(() => expect(flowStore.getState().queueItems).toHaveLength(1))
    const baselineInputRenders = inputRenders
    const baselineHistoryRenders = historyRenders
    const baselineQueueRenders = queueRenders

    for (let pct = 1; pct <= 60; pct++) {
      act(() => {
        emit('queue:item-updated', makeQueueItem(0, pct))
      })
    }

    expect(inputRenders).toBe(baselineInputRenders)
    expect(historyRenders).toBe(baselineHistoryRenders)
    expect(queueRenders).toBeGreaterThan(baselineQueueRenders)

    expect(screen.getByRole('progressbar').getAttribute('aria-valuenow')).toBe('60')
  } finally {
    firstView.unmount()
    disconnect()
  }

  // Also verify full AppView keeps the focused InputCard DOM element stable during progress bursts.
  const appStore = createDownloadFlowStore(transport)
  const user = userEvent.setup()
  render(
    <AppView
      locale="en"
      page="main"
      onBack={() => {}}
      onOpenSettings={() => {}}
      onToggleLocale={() => {}}
      flowStore={appStore}
    />,
  )
  await waitFor(() => expect(appStore.getState().queueItems).toHaveLength(1))
  const urlInput = screen.getByRole('textbox', { name: 'Enter URL' })
  await user.type(urlInput, 'https://example.com/typing')
  for (let pct = 61; pct <= 90; pct++) {
    act(() => {
      emit('queue:item-updated', makeQueueItem(0, pct))
    })
  }
  expect(document.activeElement).toBe(urlInput)
  expect((urlInput as HTMLInputElement).value).toBe('https://example.com/typing')
  expect(screen.getByRole('progressbar').getAttribute('aria-valuenow')).toBe('90')
})

test('100+ queue items render and update smoothly under rapid progress ticks', async () => {
  const items = Array.from({ length: 120 }, (_, idx) => makeQueueItem(idx, 0))
  const { transport, emit } = createEventDrivenTransport(items)
  const flowStore = createDownloadFlowStore(transport)

  const startedAt = performance.now()
  const disconnect = flowStore.getState().connectActivity()
  const connectedView = render(<ConnectedQueueCard locale="en" flowStore={flowStore} />)
  try {
    await waitFor(() => expect(flowStore.getState().queueItems).toHaveLength(120))

    expect(screen.getAllByRole('listitem')).toHaveLength(120)

    for (let step = 1; step <= 25; step++) {
      act(() => {
        emit('queue:item-updated', makeQueueItem(0, step * 4))
      })
    }

    expect(
      screen.getByRole('progressbar', { name: 'Download progress for Queue Track 0' }).getAttribute('aria-valuenow'),
    ).toBe('100')
    expect(performance.now() - startedAt).toBeLessThan(10_000)
  } finally {
    connectedView.unmount()
    disconnect()
  }

  // Standalone QueueCard also preserves row isolation across 120 items.
  const updated = [...items]
  updated[0] = makeQueueItem(0, 50)
  const view = render(<QueueCard locale="en" items={items} />)
  view.rerender(<QueueCard locale="en" items={updated} />)
  expect(within(view.container).getAllByRole('listitem')).toHaveLength(120)
})

test('500+ playlist preview entries render inside a bounded scroll region and switch quality/locale cleanly', async () => {
  const user = userEvent.setup()
  const itemTitles = Array.from({ length: 520 }, (_, idx) => `Track #${idx + 1} - Stress Entry`)
  const playlistResult: Extract<AnalyzeResult, { kind: 'playlist' }> = {
    kind: 'playlist',
    url: analysisUrls.playlist,
    title: 'Large Stress Playlist',
    author: 'Tester',
    thumbnail: null,
    site: 'YouTube',
    itemCount: itemTitles.length,
    itemTitles,
  }

  const simulator = createSimulatorTransport()
  const call = simulator.call.bind(simulator)
  const transport: AppTransport = {
    ...simulator,
    call: ((command, args) =>
      command === 'analyze_url' ? Promise.resolve(playlistResult) : call(command, args)) as AppTransport['call'],
  }
  const flowStore = createDownloadFlowStore(transport)
  flowStore.setState({ step: 'download', result: playlistResult, selectedQuality: { type: 'max' } })

  const startedAt = performance.now()
  const view = render(<PlaylistPreview locale="en" result={playlistResult} flowStore={flowStore} />)

  const region = screen.getByRole('region', { name: 'Items in list' })
  expect(region.className).toContain('max-h-[22rem]')
  const listItems = within(region).getAllByRole('listitem')
  expect(listItems).toHaveLength(520)
  expect(listItems[0].className).toContain('playlist-entry-item')
  expect(listItems[519].textContent).toBe('Track #520 - Stress Entry')

  await user.selectOptions(screen.getByRole('combobox', { name: 'Quality' }), 'min')
  expect(flowStore.getState().selectedQuality).toEqual({ type: 'min' })

  view.rerender(<PlaylistPreview locale="es" result={playlistResult} flowStore={flowStore} />)
  expect(screen.getByRole('region', { name: 'Elementos de la lista' })).toBeTruthy()
  expect(performance.now() - startedAt).toBeLessThan(10_000)
})
