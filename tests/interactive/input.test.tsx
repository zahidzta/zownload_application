// SPDX-License-Identifier: GPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 zahidzta

import { useState } from 'react'
import { act, render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { expect, test, vi } from 'vitest'
import type { AnalyzeResult } from '../../shared/contract'
import App, { AppView } from '../../src/App'
import type { DownloadFlowStore } from '../../src/components/InputCard'
import type { Locale } from '../../src/i18n'
import { createDownloadFlowStore } from '../../src/state/downloadFlow'
import { useShellStore } from '../../src/state/shell'
import { analysisUrls } from '../../src/transport/fixtures'
import { createSimulatorTransport } from '../../src/transport/simulator'
import type { AppTransport } from '../../src/transport/types'

function TestApp({ flowStore }: { flowStore: DownloadFlowStore }) {
  const [locale, setLocale] = useState<Locale>('en')
  return (
    <AppView
      locale={locale}
      page="main"
      onBack={() => {}}
      onOpenSettings={() => {}}
      onToggleLocale={() => setLocale((current) => current === 'en' ? 'es' : 'en')}
      flowStore={flowStore}
    />
  )
}

function deferred<T>() {
  let resolve!: (value: T) => void
  let reject!: (reason: unknown) => void
  const promise = new Promise<T>((resolvePromise, rejectPromise) => {
    resolve = resolvePromise
    reject = rejectPromise
  })
  return { promise, resolve, reject }
}

test('Input has keyboard-accessible format choices and Enter submits the URL', async () => {
  const user = userEvent.setup()
  const flowStore = createDownloadFlowStore(createSimulatorTransport())
  render(<TestApp flowStore={flowStore} />)

  const url = screen.getByRole('textbox', { name: 'Enter URL' })
  const mp3 = screen.getByRole('radio', { name: 'MP3 (Audio)' }) as HTMLInputElement
  const mp4 = screen.getByRole('radio', { name: 'MP4 (Video)' }) as HTMLInputElement
  expect(mp3.checked).toBe(true)
  await user.click(url)
  await user.tab()
  expect(document.activeElement).toBe(mp3)
  await user.click(mp4)
  expect(mp4.checked).toBe(true)
  await user.tab()
  await user.tab({ shift: true })
  expect(document.activeElement).toBe(mp4)
  await user.type(url, analysisUrls.single)
  await user.keyboard('{Enter}')

  await waitFor(() => expect(flowStore.getState().step).toBe('download'))
  expect(flowStore.getState().format).toBe('mp4')
  expect(screen.queryByRole('textbox', { name: 'Enter URL' })).toBeNull()
})

test('analyzing blocks duplicate submission and translated errors stay below the URL', async () => {
  const user = userEvent.setup()
  const pending = deferred<AnalyzeResult>()
  const simulator = createSimulatorTransport()
  let analyzeCalls = 0
  const transport: AppTransport = {
    ...simulator,
    call: ((command: string, args: unknown) => {
      if (command === 'analyze_url') {
        analyzeCalls++
        return pending.promise
      }
      return simulator.call(command as 'get_queue', args as Record<string, never>)
    }) as AppTransport['call'],
  }
  const flowStore = createDownloadFlowStore(transport)
  render(<TestApp flowStore={flowStore} />)

  const url = screen.getByRole('textbox', { name: 'Enter URL' })
  await user.type(url, 'not-a-url')
  await user.click(screen.getByRole('button', { name: 'Convert' }))
  const analyzing = screen.getByRole('button', { name: 'Analyzing' }) as HTMLButtonElement
  expect(analyzing.disabled).toBe(true)
  expect(analyzing.querySelector('.animate-spin')).not.toBeNull()
  await user.click(analyzing)
  expect(analyzeCalls).toBe(1)

  pending.reject({ code: 'invalid_url', detail: 'synthetic test error' })
  const error = await screen.findByRole('alert')
  expect(error.textContent).toBe('Enter a valid URL.')
  expect(error.previousElementSibling?.contains(url)).toBe(true)
  expect(url.getAttribute('aria-describedby')).toBe(error.id)
  expect(url.getAttribute('aria-invalid')).toBe('true')
  expect(flowStore.getState().step).toBe('input')

  await user.click(screen.getByRole('button', { name: 'Switch to Spanish' }))
  expect(screen.getByRole('alert').textContent).toBe('Introduce una URL válida.')
  expect(screen.getByRole('textbox', { name: 'Introduce la URL' })).toBe(url)
  expect(screen.getByRole('button', { name: 'Convertir' })).toBeTruthy()
})

test('unsupported URLs report their type in Input and an edit clears the error', async () => {
  const user = userEvent.setup()
  const flowStore = createDownloadFlowStore(createSimulatorTransport())
  render(<TestApp flowStore={flowStore} />)

  const url = screen.getByRole('textbox', { name: 'Enter URL' })
  await user.type(url, 'https://example.invalid/video')
  await user.click(screen.getByRole('button', { name: 'Convert' }))
  expect((await screen.findByRole('alert')).textContent).toBe('This site is not supported.')
  await user.type(url, '/changed')
  expect(screen.queryByRole('alert')).toBeNull()
  expect(url.getAttribute('aria-invalid')).toBeNull()
})

test('the running mock keeps its loading state visible before showing an error', async () => {
  const user = userEvent.setup()
  useShellStore.setState({ locale: 'en', page: 'main' })
  render(<App />)

  await user.type(screen.getByRole('textbox', { name: 'Enter URL' }), 'bad-url')
  await user.click(screen.getByRole('button', { name: 'Convert' }))
  expect((screen.getByRole('button', { name: 'Analyzing' }) as HTMLButtonElement).disabled).toBe(true)
  expect((await screen.findByRole('alert')).textContent).toBe('Enter a valid URL.')
})

test('clear URL button removes text and restores focus to the input', async () => {
  const user = userEvent.setup()
  const flowStore = createDownloadFlowStore(createSimulatorTransport())
  render(<TestApp flowStore={flowStore} />)

  const url = screen.getByRole('textbox', { name: 'Enter URL' }) as HTMLInputElement
  expect(screen.queryByRole('button', { name: 'Clear URL' })).toBeNull()

  await user.type(url, 'https://youtu.be/uW13KuRrg1g')
  const clear = screen.getByRole('button', { name: 'Clear URL' })
  await user.click(clear)

  expect(url.value).toBe('')
  expect(document.activeElement).toBe(url)
  expect(screen.queryByRole('button', { name: 'Clear URL' })).toBeNull()
})

test('Android back event returns to Input from Settings, single preview, and playlist preview', async () => {
  const user = userEvent.setup()
  const setCanGoBack = vi.fn()
  window.__zownloadAndroid = { setCanGoBack }
  try {
    const flowStore = createDownloadFlowStore(createSimulatorTransport())
    function ShellTest() {
      const page = useShellStore((state) => state.page)
      return (
        <AppView
          locale="en"
          page={page}
          onBack={() => useShellStore.getState().closeSettings()}
          onOpenSettings={() => useShellStore.getState().openSettings()}
          onToggleLocale={() => {}}
          flowStore={flowStore}
        />
      )
    }
    useShellStore.setState({ locale: 'en', page: 'main' })
    render(<ShellTest />)
    expect(setCanGoBack).toHaveBeenLastCalledWith(false)

    await user.click(screen.getByRole('button', { name: 'Settings' }))
    expect(setCanGoBack).toHaveBeenLastCalledWith(true)
    act(() => { window.dispatchEvent(new CustomEvent('zownload:android-back')) })
    expect(useShellStore.getState().page).toBe('main')
    expect(setCanGoBack).toHaveBeenLastCalledWith(false)

    await user.type(screen.getByRole('textbox', { name: 'Enter URL' }), analysisUrls.single)
    await user.click(screen.getByRole('button', { name: 'Convert' }))
    await waitFor(() => expect(flowStore.getState().step).toBe('download'))
    expect(setCanGoBack).toHaveBeenLastCalledWith(true)
    act(() => { window.dispatchEvent(new CustomEvent('zownload:android-back')) })
    expect(flowStore.getState().step).toBe('input')
    expect(setCanGoBack).toHaveBeenLastCalledWith(false)

    await user.click(screen.getByRole('button', { name: 'Clear URL' }))
    await user.type(screen.getByRole('textbox', { name: 'Enter URL' }), analysisUrls.playlist)
    await user.click(screen.getByRole('button', { name: 'Convert' }))
    await waitFor(() => expect(flowStore.getState().result?.kind).toBe('playlist'))
    expect(setCanGoBack).toHaveBeenLastCalledWith(true)
    act(() => { window.dispatchEvent(new CustomEvent('zownload:android-back')) })
    expect(flowStore.getState().step).toBe('input')
  } finally {
    delete window.__zownloadAndroid
  }
})

test('Android shared URLs populate the input on cold and warm starts with translated notice', async () => {
  const flowStore = createDownloadFlowStore(createSimulatorTransport())
  let pending: string | null = 'https://youtu.be/uW13KuRrg1g'
  window.__zownloadAndroid = {
    consumePendingSharedUrl: () => {
      const value = pending
      pending = null
      return value
    },
  }
  try {
    useShellStore.setState({ locale: 'es', page: 'settings' })
    function LocaleShell() {
      const locale = useShellStore((state) => state.locale)
      const page = useShellStore((state) => state.page)
      return (
        <AppView
          locale={locale}
          page={page}
          onBack={() => useShellStore.getState().closeSettings()}
          onOpenSettings={() => useShellStore.getState().openSettings()}
          onToggleLocale={() => {}}
          flowStore={flowStore}
        />
      )
    }
    render(<LocaleShell />)
    const url = screen.getByRole('textbox', { name: 'Introduce la URL' }) as HTMLInputElement
    expect(url.value).toBe('https://youtu.be/uW13KuRrg1g')
    expect(useShellStore.getState().page).toBe('main')
    expect(screen.getByRole('status').textContent).toBe('La URL se pegó correctamente. Solo selecciona el formato y presiona Convertir.')

    act(() => { useShellStore.setState({ locale: 'en', page: 'settings' }) })
    pending = 'https://www.youtube.com/playlist?list=PL6B3937A5D230E335'
    act(() => { window.dispatchEvent(new CustomEvent('zownload:shared-url')) })
    expect((screen.getByRole('textbox', { name: 'Enter URL' }) as HTMLInputElement).value).toBe('https://www.youtube.com/playlist?list=PL6B3937A5D230E335')
    expect(useShellStore.getState().page).toBe('main')
    expect(screen.getByRole('status').textContent).toBe('URL pasted successfully. Just select the format and press Convert.')
  } finally {
    delete window.__zownloadAndroid
  }
})
