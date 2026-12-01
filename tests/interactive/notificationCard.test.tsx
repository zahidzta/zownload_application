// SPDX-License-Identifier: GPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 zahidzta

import { act, render, screen, waitFor, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { expect, test, vi } from 'vitest'
import { AppView } from '../../src/App'
import { NotificationCard } from '../../src/components/NotificationCard'
import { createDownloadFlowStore } from '../../src/state/downloadFlow'
import { analysisUrls } from '../../src/transport/fixtures'
import { createMemoryMockStorage } from '../../src/transport/mockStorage'
import { createManualSimulatorClock, createSimulatorTransport } from '../../src/transport/simulator'
import type { AppTransport } from '../../src/transport/types'

const request = {
  url: analysisUrls.single, format: 'mp3' as const,
  quality: { type: 'audio' as const, bitrate: 128 }, isPlaylist: false,
}
const viewProps = { page: 'main' as const, onBack: () => {}, onToggleLocale: () => {}, onOpenSettings: () => {} }

test('playlist failure notification shows durable counts in both languages', () => {
  const notifications = [
    { id: 'playlist', title: 'Album', error: { code: 'unknown' as const, detail: 'playlist_summary:2:1' } },
    { id: 'disk-full', title: 'Album', error: { code: 'disk_full' as const, detail: 'playlist_summary:1:1' } },
  ]
  const view = render(<NotificationCard locale="en" notifications={notifications} />)
  const english = screen.getAllByRole('alert')
  expect(english[0].textContent).toContain('2 correct, 1 failed')
  expect(english[1].textContent).toContain('Not enough storage space. 1 correct, 1 failed')
  view.rerender(<NotificationCard locale="es" notifications={notifications} />)
  const spanish = screen.getAllByRole('alert')
  expect(spanish[0].textContent).toContain('2 correctos, 1 fallidos')
  expect(spanish[1].textContent).toContain('No hay suficiente espacio de almacenamiento. 1 correctos, 1 fallidos')
  view.unmount()
})

test('terminal failure stays announced after queue removal, UI recreation, and mock transport restart', async () => {
  const storage = createMemoryMockStorage()
  const clock = createManualSimulatorClock()
  const transport = createSimulatorTransport({ storage, clock, outcomes: { [analysisUrls.single]: 'failed' } })
  const id = await transport.call('enqueue_download', { request })
  clock.advanceBy(8000)
  expect(await transport.call('get_queue', {})).toEqual([])

  const firstStore = createDownloadFlowStore(transport)
  const first = render(<AppView {...viewProps} locale="en" flowStore={firstStore} />)
  const notification = await screen.findByRole('region', { name: 'Download errors' })
  await waitFor(() => expect(within(notification).getByRole('alert').textContent).toContain('Something went wrong.'))
  expect(notification.classList.contains('notification-toast')).toBe(true)
  expect(screen.getByRole('main').contains(notification)).toBe(false)
  expect(firstStore.getState().notifications.map((note) => note.id)).toEqual([id])
  first.rerender(<AppView {...viewProps} locale="es" flowStore={firstStore} />)
  expect(screen.getByRole('region', { name: 'Errores de descarga' }).textContent).toContain('Ocurrió un error.')
  first.rerender(<AppView {...viewProps} page="settings" locale="es" flowStore={firstStore} />)
  expect(screen.getByRole('region', { name: 'Errores de descarga' })).not.toBeNull()
  first.unmount()

  const recreated = render(<AppView {...viewProps} locale="es" flowStore={firstStore} />)
  await waitFor(() => expect(screen.getByRole('region', { name: 'Errores de descarga' }).getAttribute('tabindex')).toBe('-1'))
  expect(within(screen.getByRole('region', { name: 'Errores de descarga' })).getByRole('alert').textContent).toContain('Ocurrió un error.')
  recreated.unmount()

  const restarted = createSimulatorTransport({ storage, clock: createManualSimulatorClock() })
  const secondStore = createDownloadFlowStore(restarted)
  const second = render(<AppView {...viewProps} locale="en" flowStore={secondStore} />)
  await waitFor(() => expect(secondStore.getState().notifications.map((note) => note.id)).toEqual([id]))
  expect(within(screen.getByRole('region', { name: 'Download errors' })).getByRole('alert').textContent).toContain('Something went wrong.')
  second.unmount()
})

test('dismissal waits for success, preserves a failed notification, and restores focus after removal', async () => {
  const storage = createMemoryMockStorage()
  const seedClock = createManualSimulatorClock()
  const seed = createSimulatorTransport({ storage, clock: seedClock, outcomes: { [analysisUrls.single]: 'failed' } })
  const id = await seed.call('enqueue_download', { request })
  seedClock.advanceBy(8000)
  const snapshot = storage.load()!
  snapshot.notifications[0].error = { code: 'disk_full', detail: 'Raw engine output' }
  storage.save(snapshot)

  const simulator = createSimulatorTransport({ storage, clock: createManualSimulatorClock() })
  const originalCall = simulator.call.bind(simulator)
  let rejectFirst!: (reason: unknown) => void
  let resolveSuccess!: () => void
  let firstAttempt = true
  const transport: AppTransport = {
    ...simulator,
    call: ((command, args) => {
      if (command === 'dismiss_error_notification' && firstAttempt) {
        firstAttempt = false
        return new Promise<void>((_resolve, reject) => { rejectFirst = reject })
      }
      if (command === 'dismiss_error_notification') {
        return originalCall(command, args).then(() => new Promise<void>((resolve) => { resolveSuccess = resolve }))
      }
      return originalCall(command, args)
    }) as AppTransport['call'],
  }
  const flowStore = createDownloadFlowStore(transport)
  const view = render(<AppView {...viewProps} locale="en" flowStore={flowStore} />)
  const card = await screen.findByRole('region', { name: 'Download errors' })
  await waitFor(() => expect(within(card).getByRole('alert').textContent).toContain('Not enough storage space.'))
  expect(card.textContent).not.toContain('Raw engine output')
  const dismiss = within(card).getByRole('button', { name: /Dismiss error for/ })
  await userEvent.setup().click(dismiss)
  await waitFor(() => expect(dismiss.hasAttribute('disabled')).toBe(true))
  expect(within(card).getByRole('alert')).not.toBeNull()
  rejectFirst({ code: 'permission_denied', detail: null })
  await waitFor(() => expect(dismiss.hasAttribute('disabled')).toBe(false))
  expect(within(card).getByRole('alert')).not.toBeNull()
  expect(document.activeElement).toBe(dismiss)
  expect(await simulator.call('get_error_notifications', {})).toHaveLength(1)

  await userEvent.setup().click(dismiss)
  await waitFor(() => expect(resolveSuccess).toBeDefined())
  await waitFor(async () => expect(await simulator.call('get_error_notifications', {})).toEqual([]))
  expect(within(card).getByRole('alert')).not.toBeNull()
  resolveSuccess()
  await waitFor(() => expect(screen.queryByRole('region', { name: 'Download errors' })).toBeNull())
  expect(document.activeElement).toBe(screen.getByRole('button', { name: 'Go to home' }))
  expect(await simulator.call('get_error_notifications', {})).toEqual([])
  expect(flowStore.getState().notifications).toEqual([])
  expect(id).toBeTruthy()
  view.unmount()
})

async function flushAsync() {
  for (let i = 0; i < 6; i++) {
    await Promise.resolve()
  }
}

test('completed download alert shows for 3 seconds only on new successful completions', async () => {
  const storage = createMemoryMockStorage()
  const seedClock = createManualSimulatorClock()
  const seedTransport = createSimulatorTransport({ storage, clock: seedClock })
  await seedTransport.call('enqueue_download', { request })
  seedClock.advanceBy(8000)

  const clock = createManualSimulatorClock()
  const transport = createSimulatorTransport({ storage, clock })
  const flowStore = createDownloadFlowStore(transport)

  vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] })
  try {
    const view = render(<AppView {...viewProps} locale="en" flowStore={flowStore} />)
    await act(flushAsync)
    expect(flowStore.getState().historyEntries).toHaveLength(1)
    // Pre-existing history at startup must not trigger the completion alert.
    expect(screen.queryByRole('status')).toBeNull()

    await act(async () => {
      await transport.call('enqueue_download', { request })
      clock.advanceBy(8000)
      await flushAsync()
    })

    const status = screen.getByRole('status')
    expect(status.className).toContain('completed-toast')
    expect(status.className).toContain('border-selection-border')
    expect(status.className).toContain('text-accent-text')
    expect(status.textContent).toContain('Download complete')
    expect(status.textContent).toContain('10號風...')

    view.rerender(<AppView {...viewProps} locale="es" flowStore={flowStore} />)
    expect(screen.getByRole('status').textContent).toContain('Descarga completada')

    act(() => {
      vi.advanceTimersByTime(2999)
    })
    expect(screen.getByRole('status')).not.toBeNull()

    act(() => {
      vi.advanceTimersByTime(1)
    })
    expect(screen.queryByRole('status')).toBeNull()

    // Deleting and clearing history must not trigger a completion alert.
    const entryId = flowStore.getState().historyEntries[0].id
    await act(async () => {
      await flowStore.getState().deleteHistoryEntry(entryId)
      await flushAsync()
    })
    expect(screen.queryByRole('status')).toBeNull()
    await act(async () => {
      await flowStore.getState().clearHistory()
      await flushAsync()
    })
    expect(screen.queryByRole('status')).toBeNull()
    view.unmount()

    // A terminal failure must not trigger the completion alert.
    const failedClock = createManualSimulatorClock()
    const failedTransport = createSimulatorTransport({
      clock: failedClock,
      outcomes: { [analysisUrls.playlist]: 'failed' },
    })
    const failedStore = createDownloadFlowStore(failedTransport)
    const failedView = render(<AppView {...viewProps} locale="en" flowStore={failedStore} />)
    await act(flushAsync)
    await act(async () => {
      await failedTransport.call('enqueue_download', {
        request: { url: analysisUrls.playlist, format: 'mp4', quality: { type: 'max' }, isPlaylist: true },
      })
      failedClock.advanceBy(12000)
      await flushAsync()
    })
    expect(screen.getByRole('region', { name: 'Download errors' })).not.toBeNull()
    expect(screen.queryByRole('status')).toBeNull()
    failedView.unmount()
  } finally {
    vi.useRealTimers()
  }
})
