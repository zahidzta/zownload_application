// SPDX-License-Identifier: GPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 zahidzta

import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { useState } from 'react'
import { expect, test, vi } from 'vitest'
import { AppView } from '../../src/App'
import { formatDownloadDir } from '../../src/components/SettingsShell'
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

test('formatDownloadDir formats desktop paths and Android SAF tree URIs cleanly', () => {
  expect(formatDownloadDir('C:/Media/Zownload', 'en')).toBe('C:/Media/Zownload')
  expect(
    formatDownloadDir(
      'content://com.android.externalstorage.documents/tree/primary%3AMusic%2FZownload',
      'en',
    ),
  ).toBe('Music/Zownload')
  expect(
    formatDownloadDir('content://com.android.externalstorage.documents/tree/primary%3A', 'en'),
  ).toBe('Internal storage')
  expect(
    formatDownloadDir('content://com.android.externalstorage.documents/tree/primary%3A', 'es'),
  ).toBe('Almacenamiento interno')
  expect(
    formatDownloadDir('content://com.android.externalstorage.documents/tree/1234-5678%3AMedia%2FAudio', 'en'),
  ).toBe('1234-5678/Media/Audio')
  expect(
    formatDownloadDir('content://com.android.externalstorage.documents/tree/raw%3A%2Fstorage%2Femulated%2F0%2FDownload%2FMix', 'en'),
  ).toBe('Download/Mix')
})

test('Android picks, displays, persists, and resets download folder while keeping engine and app updates separate', async () => {
  const userAgent = vi.spyOn(navigator, 'userAgent', 'get').mockReturnValue('Mozilla/5.0 (Linux; Android 15)')
  const previousAndroid = window.__zownloadAndroid
  const storage = createMemoryMockStorage()
  const store = createDownloadFlowStore(createSimulatorTransport({ storage }))
  const treeUri = 'content://com.android.externalstorage.documents/tree/primary%3AMusic%2FZownload'
  let nextResult: { uri: string | null; error: string | null } = { uri: null, error: null }
  const pickDownloadFolder = vi.fn(() => {
    window.dispatchEvent(new CustomEvent('zownload:folder-picked', { detail: nextResult }))
  })
  window.__zownloadAndroid = { pickDownloadFolder }
  try {
    render(<AppView locale="en" page="settings" flowStore={store}
      onBack={() => {}} onOpenSettings={() => {}} onToggleLocale={() => {}} />)
    const user = userEvent.setup()
    await waitFor(() => expect(screen.getByRole('button', { name: 'Choose folder' }).hasAttribute('disabled')).toBe(false))
    expect(screen.getByText('Download folder')).toBeTruthy()
    expect(screen.getByText('System Downloads folder')).toBeTruthy()

    // Cancelling leaves the default untouched.
    await user.click(screen.getByRole('button', { name: 'Choose folder' }))
    await waitFor(() => expect(pickDownloadFolder).toHaveBeenCalledTimes(1))
    expect(store.getState().settings?.downloadDir).toBeNull()

    // Reporting an error displays the inline picker alert.
    nextResult = { uri: null, error: 'permission_denied' }
    await user.click(screen.getByRole('button', { name: 'Choose folder' }))
    await waitFor(() => expect(screen.getByRole('alert').textContent).toContain('Could not open the folder picker.'))

    // Selecting a tree URI saves it and displays the human-readable path.
    nextResult = { uri: treeUri, error: null }
    await user.click(screen.getByRole('button', { name: 'Choose folder' }))
    await waitFor(() => expect(store.getState().settings?.downloadDir).toBe(treeUri))
    expect(screen.getByText('Music/Zownload')).toBeTruthy()

    // Resetting restores the system Downloads default.
    await user.click(screen.getByRole('button', { name: 'Use system Downloads' }))
    await waitFor(() => expect(store.getState().settings?.downloadDir).toBeNull())
    expect(screen.getByText('System Downloads folder')).toBeTruthy()

    await user.click(screen.getByRole('button', { name: 'Check engine update' }))
    await waitFor(() => {
      expect(screen.getAllByRole('status').some((status) =>
        status.textContent?.includes('Engine update available:'))).toBe(true)
    })
    await user.click(screen.getByRole('button', { name: 'Update engine' }))
    await waitFor(() => {
      expect(screen.getAllByRole('status').some((status) =>
        status.textContent?.includes('Engine update completed:'))).toBe(true)
    })
    expect(screen.getByRole('heading', { name: 'Zownload updates' })).toBeTruthy()
    expect(screen.queryByRole('button', { name: 'Update Zownload' })).toBeNull()
  } finally {
    window.__zownloadAndroid = previousAndroid
    userAgent.mockRestore()
  }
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

test('FR-62 Developer information displays author, GitHub icon, version, license, repo, and opens links safely in en and es', async () => {
  const store = createDownloadFlowStore(createSimulatorTransport())
  const openedUrls: string[] = []
  const openExternalUrl = vi.fn((url: string) => {
    openedUrls.push(url)
    return true
  })
  const view = render(
    <AppView
      locale="en"
      page="settings"
      flowStore={store}
      onBack={() => {}}
      onOpenSettings={() => {}}
      onToggleLocale={() => {}}
      openExternalUrl={openExternalUrl}
    />,
  )
  const user = userEvent.setup()

  const tauriConf = JSON.parse(
    readFileSync(resolve(process.cwd(), 'src-tauri/tauri.conf.json'), 'utf8'),
  ) as { version?: string }
  const expectedVersion = tauriConf.version ?? ''
  expect(expectedVersion).toMatch(/^\d+\.\d+\.\d+/)

  expect(screen.getByRole('heading', { name: 'Developer information', level: 3 })).toBeTruthy()
  expect(screen.getByText('Zownload is an open-source project.')).toBeTruthy()
  expect(screen.getByText(expectedVersion)).toBeTruthy()
  expect(screen.getByText('GPL-3.0-or-later')).toBeTruthy()

  const authorLink = screen.getByRole('link', { name: 'zahidzta' })
  expect(authorLink.getAttribute('href')).toBe('https://github.com/zahidzta')
  expect(authorLink.firstElementChild?.tagName.toLowerCase()).toBe('svg')
  expect(authorLink.firstElementChild?.getAttribute('aria-hidden')).toBe('true')

  const repoLink = screen.getByRole('link', { name: 'https://github.com/zahidzta/zownload_application' })
  expect(repoLink.getAttribute('href')).toBe('https://github.com/zahidzta/zownload_application')

  await user.click(authorLink)
  await user.click(repoLink)
  expect(openedUrls).toEqual([
    'https://github.com/zahidzta',
    'https://github.com/zahidzta/zownload_application',
  ])

  view.rerender(
    <AppView
      locale="es"
      page="settings"
      flowStore={store}
      onBack={() => {}}
      onOpenSettings={() => {}}
      onToggleLocale={() => {}}
      openExternalUrl={() => false}
    />,
  )
  expect(screen.getByRole('heading', { name: 'Información del desarrollador', level: 3 })).toBeTruthy()
  expect(screen.getByText('Zownload es un proyecto de código abierto.')).toBeTruthy()
  expect(screen.getByText('Autor')).toBeTruthy()
  expect(screen.getByText('Versión')).toBeTruthy()
  expect(screen.getByText('Licencia')).toBeTruthy()
  expect(screen.getByText('Repositorio')).toBeTruthy()

  await user.click(screen.getByRole('link', { name: 'zahidzta' }))
  await waitFor(() =>
    expect(screen.getByRole('alert').textContent).toContain('No se pudo abrir el enlace en tu navegador.'),
  )
})

test('FR-62 Developer links invoke Android bridge without navigating WebView', async () => {
  const userAgent = vi.spyOn(navigator, 'userAgent', 'get').mockReturnValue('Mozilla/5.0 (Linux; Android 10)')
  const previousAndroid = window.__zownloadAndroid
  const openExternalUrl = vi.fn(() => true)
  window.__zownloadAndroid = { openExternalUrl }
  const store = createDownloadFlowStore(createSimulatorTransport())
  try {
    render(
      <AppView
        locale="en"
        page="settings"
        flowStore={store}
        onBack={() => {}}
        onOpenSettings={() => {}}
        onToggleLocale={() => {}}
      />,
    )
    const user = userEvent.setup()
    await user.click(screen.getByRole('link', { name: 'zahidzta' }))
    await waitFor(() => expect(openExternalUrl).toHaveBeenCalledWith('https://github.com/zahidzta'))
  } finally {
    window.__zownloadAndroid = previousAndroid
    userAgent.mockRestore()
  }
})
