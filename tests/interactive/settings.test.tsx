// SPDX-License-Identifier: GPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 zahidzta

import { render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { useState } from 'react'
import { expect, test, vi } from 'vitest'
import { AppView } from '../../src/App'
import type { Locale } from '../../src/i18n'
import { createDownloadFlowStore } from '../../src/state/downloadFlow'
import { createMemoryMockStorage } from '../../src/transport/mockStorage'
import { createManualSimulatorClock, createSimulatorTransport } from '../../src/transport/simulator'

test('Settings choices persist, picker cancellation leaves the path alone, and language changes immediately', async () => {
  const storage = createMemoryMockStorage()
  const transport = createSimulatorTransport({ storage })
  const store = createDownloadFlowStore(transport)
  const pickFolder = vi.fn<() => Promise<string | null>>()
    .mockResolvedValueOnce(null).mockResolvedValueOnce('C:/Media/Zownload')
  function View() {
    const [locale, setLocale] = useState<Locale>('en')
    return <AppView locale={locale} page="settings" flowStore={store}
      onBack={() => {}} onOpenSettings={() => {}} onToggleLocale={() => {
        const language = locale === 'en' ? 'es' : 'en'
        setLocale(language)
        void store.getState().saveSettings({ language })
      }}
      pickFolder={pickFolder} />
  }
  const user = userEvent.setup()
  const view = render(<View />)
  const back = screen.getByRole('button', { name: 'Back to downloads' })
  expect(document.activeElement).toBe(back)
  expect(back.querySelector('svg path')?.getAttribute('d')).toBe('m12 5-7 7 7 7M5 12h14')
  await waitFor(() => expect(screen.getByRole('combobox', { name: 'Language' }).hasAttribute('disabled')).toBe(false))

  await user.click(screen.getByRole('button', { name: 'Choose folder' }))
  await waitFor(() => expect(pickFolder).toHaveBeenCalledTimes(1))
  expect(store.getState().settings?.downloadDir).toBeNull()
  await user.click(screen.getByRole('button', { name: 'Choose folder' }))
  await waitFor(() => expect(store.getState().settings?.downloadDir).toBe('C:/Media/Zownload'))
  expect(screen.getByText('C:/Media/Zownload')).toBeTruthy()

  await user.click(screen.getByRole('checkbox', { name: 'Download a playlist as a .zip file' }))
  await user.selectOptions(screen.getByRole('combobox', { name: 'Language' }), 'es')
  expect(screen.getByRole('heading', { name: 'Configuración', level: 2 })).toBeTruthy()
  await waitFor(async () => expect(await transport.call('get_settings', {})).toEqual({
    language: 'es', zipPlaylists: true, downloadDir: 'C:/Media/Zownload',
  }))
  view.unmount()

  const restarted = createSimulatorTransport({ storage })
  expect(await restarted.call('get_settings', {})).toEqual({
    language: 'es', zipPlaylists: true, downloadDir: 'C:/Media/Zownload',
  })
})

test('Android hides folder selection and engine update remains separate from app updates', async () => {
  const userAgent = vi.spyOn(navigator, 'userAgent', 'get').mockReturnValue('Mozilla/5.0 (Linux; Android 15)')
  const store = createDownloadFlowStore(createSimulatorTransport())
  render(<AppView locale="en" page="settings" flowStore={store}
    onBack={() => {}} onOpenSettings={() => {}} onToggleLocale={() => {}} />)
  expect(screen.queryByRole('button', { name: 'Choose folder' })).toBeNull()
  expect(screen.queryByText('Download folder')).toBeNull()
  await userEvent.setup().click(screen.getByRole('button', { name: 'Check engine update' }))
  await waitFor(() => {
    expect(screen.getAllByRole('status').some((status) =>
      status.textContent?.includes('Engine update available:'))).toBe(true)
  })
  await userEvent.setup().click(screen.getByRole('button', { name: 'Update engine' }))
  await waitFor(() => {
    expect(screen.getAllByRole('status').some((status) =>
      status.textContent?.includes('Engine update completed:'))).toBe(true)
  })
  expect(screen.getByRole('heading', { name: 'Zownload updates' })).toBeTruthy()
  expect(screen.queryByRole('button', { name: 'Update Zownload' })).toBeNull()
  userAgent.mockRestore()
})

test('stable app update action persists across UI recreation and runs only after the user clicks it', async () => {
  const clock = createManualSimulatorClock()
  const storage = createMemoryMockStorage()
  const first = createSimulatorTransport({ clock, storage, appUpdateAvailable: true })
  const firstStore = createDownloadFlowStore(first)
  const firstView = render(<AppView locale="en" page="settings" flowStore={firstStore}
    onBack={() => {}} onOpenSettings={() => {}} onToggleLocale={() => {}} />)
  await waitFor(() => expect(screen.getByRole('button', { name: 'Update Zownload' })).toBeTruthy())
  expect(screen.getByRole('status').textContent).toContain('0.0.1 → 0.0.2')
  firstView.unmount()

  const reopened = createSimulatorTransport({ clock, storage, appUpdateAvailable: false })
  const reopenedStore = createDownloadFlowStore(reopened)
  render(<AppView locale="en" page="settings" flowStore={reopenedStore}
    onBack={() => {}} onOpenSettings={() => {}} onToggleLocale={() => {}} />)
  const user = userEvent.setup()
  const updateButton = await screen.findByRole('button', { name: 'Update Zownload' })
  await user.click(updateButton)
  await waitFor(() => expect(screen.getByRole('status').textContent).toContain('Zownload is up to date.'))
  expect(screen.queryByRole('button', { name: 'Update Zownload' })).toBeNull()
})

test('opening a direct package link keeps the app update available until the app version changes', async () => {
  const transport = createSimulatorTransport({ appUpdateAvailable: true, appUpdateInstallOpensLink: true })
  const store = createDownloadFlowStore(transport)
  render(<AppView locale="en" page="settings" flowStore={store}
    onBack={() => {}} onOpenSettings={() => {}} onToggleLocale={() => {}} />)
  const user = userEvent.setup()
  await user.click(await screen.findByRole('button', { name: 'Update Zownload' }))
  await waitFor(() => expect(screen.getByRole('status').textContent).toContain('0.0.1 → 0.0.2'))
  expect(screen.getByRole('button', { name: 'Update Zownload' })).toBeTruthy()
})

test('Android app updates render Download new APK in en and es and open the link without hiding the notice', async () => {
  const userAgent = vi.spyOn(navigator, 'userAgent', 'get').mockReturnValue('Mozilla/5.0 (Linux; Android 10)')
  try {
    const transport = createSimulatorTransport({
      appUpdateAvailable: true,
      appUpdateVersion: '0.0.9',
      appUpdateInstallOpensLink: true,
    })
    const callSpy = vi.spyOn(transport, 'call')
    const store = createDownloadFlowStore(transport)
    const view = render(<AppView locale="en" page="settings" flowStore={store}
      onBack={() => {}} onOpenSettings={() => {}} onToggleLocale={() => {}} />)
    const user = userEvent.setup()
    const androidButton = await screen.findByRole('button', { name: 'Download new APK' })
    expect(screen.queryByRole('button', { name: 'Update Zownload' })).toBeNull()
    await user.click(androidButton)
    await waitFor(() => expect(callSpy).toHaveBeenCalledWith('app_update_install', {}))
    expect(screen.getByRole('status').textContent).toContain('0.0.1 → 0.0.9')
    expect(screen.getByRole('button', { name: 'Download new APK' })).toBeTruthy()

    view.rerender(<AppView locale="es" page="settings" flowStore={store}
      onBack={() => {}} onOpenSettings={() => {}} onToggleLocale={() => {}} />)
    expect(screen.getByRole('button', { name: 'Descargar nuevo APK' })).toBeTruthy()
  } finally {
    userAgent.mockRestore()
  }
})
