// SPDX-License-Identifier: GPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 zahidzta

import { AppShellView } from './components/AppShell'
import { CompletedDownloadToast } from './components/CompletedDownloadToast'
import { HeaderView } from './components/Header'
import { InputCard, type DownloadFlowStore } from './components/InputCard'
import { NotificationCard } from './components/NotificationCard'
import { PlaylistPreview } from './components/PlaylistPreview'
import { SettingsShell, type FolderPicker } from './components/SettingsShell'
import { SinglePreview } from './components/SinglePreview'
import type { Locale } from './i18n'
import { useShellStore } from './state/shell'
import type { ShellPage } from './state/shell'
import { createDownloadFlowStore } from './state/downloadFlow'
import { createRuntimeTransport, usesTauriNativeTransport } from './transport/runtime'
import { tauriTransport } from './transport/tauri'
import type { AppTransport } from './transport/types'
import { isTauri } from '@tauri-apps/api/core'
import { useStore } from 'zustand'
import { useCallback, useEffect, useRef } from 'react'
import { t } from './i18n'

declare global {
  interface Window {
    __zownloadAndroid?: {
      setCanGoBack?: (canGoBack: boolean) => void
      consumePendingSharedUrl?: () => string | null
      pickDownloadFolder?: () => void
      openExternalUrl?: (url: string) => boolean
    }
  }
}

function createDevPreviewTransport(): AppTransport {
  let pending: Promise<AppTransport> | null = null
  const load = (): Promise<AppTransport> => {
    if (!pending) {
      pending = Promise.all([
        import('./transport/simulator'),
        import('./transport/mockStorage'),
      ]).then(([{ createSimulatorTransport }, { createBrowserMockStorage, createMemoryMockStorage }]) => {
        const storage = (() => {
          try {
            return typeof window === 'undefined'
              ? createMemoryMockStorage()
              : createBrowserMockStorage(window.localStorage)
          } catch {
            return createMemoryMockStorage()
          }
        })()
        const simulator = createSimulatorTransport({ storage })
        // Keep browser preview loading inspectable while native analysis runs in Rust.
        return {
          call: async (command, args) => {
            if (command === 'analyze_url') await new Promise((resolve) => setTimeout(resolve, 900))
            return simulator.call(command, args)
          },
          on: (name, handler) => simulator.on(name, handler),
        }
      })
    }
    return pending
  }
  return {
    call: (command, args) => load().then((transport) => transport.call(command, args)),
    on: async (name, handler) => {
      const transport = await load()
      return transport.on(name, handler)
    },
  }
}

const native = usesTauriNativeTransport(isTauri())
const appTransport = import.meta.env.DEV
  ? createRuntimeTransport({
      native,
      nativeTransport: tauriTransport,
      simulatorTransport: native ? null : createDevPreviewTransport(),
    })
  : tauriTransport
const appFlowStore = createDownloadFlowStore(appTransport)

interface AppViewProps {
  locale: Locale
  page: ShellPage
  onBack: () => void
  onGoHome?: () => void
  onToggleLocale: () => void
  onOpenSettings: () => void
  flowStore?: DownloadFlowStore
  isAndroid?: boolean
  pickFolder?: FolderPicker
  openExternalUrl?: (url: string) => boolean | void | Promise<boolean | void>
}

function ConnectedSyncAlerts({ locale, flowStore }: { locale: Locale; flowStore: DownloadFlowStore }) {
  const syncError = useStore(flowStore, (state) => state.syncError)
  const actionError = useStore(flowStore, (state) => state.actionError)

  return (
    <>
      {syncError && (
        <div className="mx-auto w-full max-w-[75rem] px-shell-inline pt-card xl:px-0">
          <div role="alert" className="rounded-control border border-red-400 bg-card p-4 text-small text-red-400">
            {t(locale, 'activity.syncError')}
            <button type="button" className="ml-3 min-h-11 underline" onClick={() => { void flowStore.getState().retryActivity() }}>
              {t(locale, 'activity.retry')}
            </button>
          </div>
        </div>
      )}
      {actionError && (
        <div className="mx-auto w-full max-w-[75rem] px-shell-inline pt-card xl:px-0">
          <p role="alert" className="rounded-control border border-danger bg-card p-4 text-small text-danger">
            {t(locale, 'activity.actionError')}
          </p>
        </div>
      )}
    </>
  )
}

function ConnectedMainSlot({ locale, flowStore }: { locale: Locale; flowStore: DownloadFlowStore }) {
  const step = useStore(flowStore, (state) => state.step)
  const result = useStore(flowStore, (state) => state.result)

  if (step === 'input') return <InputCard locale={locale} flowStore={flowStore} />
  if (result?.kind === 'single') return <SinglePreview locale={locale} result={result} flowStore={flowStore} />
  if (result?.kind === 'playlist') return <PlaylistPreview locale={locale} result={result} flowStore={flowStore} />
  return null
}

function ConnectedNotificationCard({ locale, flowStore }: { locale: Locale; flowStore: DownloadFlowStore }) {
  const notifications = useStore(flowStore, (state) => state.notifications)
  const notificationActionId = useStore(flowStore, (state) => state.notificationActionId)
  const onDismiss = useCallback((id: string) => { void flowStore.getState().dismissNotification(id) }, [flowStore])

  return (
    <NotificationCard locale={locale} notifications={notifications} busyId={notificationActionId}
      onDismiss={onDismiss} />
  )
}

function ConnectedCompletedToast({ locale, flowStore }: { locale: Locale; flowStore: DownloadFlowStore }) {
  const notice = useStore(flowStore, (state) => state.completedNotice)
  return <CompletedDownloadToast locale={locale} notice={notice} />
}

export function AppView({ locale, page, onBack, onGoHome, onToggleLocale, onOpenSettings, flowStore = appFlowStore,
  isAndroid, pickFolder, openExternalUrl }: AppViewProps) {
  const step = useStore(flowStore, (state) => state.step)

  const pageRef = useRef(page)
  pageRef.current = page
  const onBackRef = useRef(onBack)
  onBackRef.current = onBack
  const onGoHomeRef = useRef(onGoHome)
  onGoHomeRef.current = onGoHome

  const handleGoHome = useCallback(() => {
    if (onGoHomeRef.current) {
      onGoHomeRef.current()
      return
    }
    if (pageRef.current === 'settings') onBackRef.current()
    if (flowStore.getState().step !== 'input' && !flowStore.getState().enqueuing) {
      flowStore.getState().back()
    }
  }, [flowStore])

  useEffect(() => {
    if (typeof document !== 'undefined') {
      document.documentElement.lang = locale
    }
  }, [locale])

  const prevPageRef = useRef(page)
  useEffect(() => {
    const previous = prevPageRef.current
    prevPageRef.current = page
    if (previous === 'settings' && page === 'main' && typeof document !== 'undefined') {
      const trigger =
        document.querySelector<HTMLButtonElement>('header button[data-settings-trigger="true"]') ??
        document.querySelector<HTMLButtonElement>('header div:last-child button:last-of-type')
      trigger?.focus()
    }
  }, [page])

  const prevStepRef = useRef(step)
  useEffect(() => {
    const previous = prevStepRef.current
    prevStepRef.current = step
    if (page === 'main' && previous === 'download' && step === 'input' && typeof document !== 'undefined') {
      document.querySelector<HTMLInputElement>('input[data-url-input="true"]')?.focus()
    }
  }, [page, step])

  useEffect(() => {
    return flowStore.getState().connectActivity()
  }, [flowStore])

  useEffect(() => {
    const canGoBack = page === 'settings' || step === 'download'
    window.__zownloadAndroid?.setCanGoBack?.(canGoBack)
    return () => {
      window.__zownloadAndroid?.setCanGoBack?.(false)
    }
  }, [page, step])

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key !== 'Escape' || event.defaultPrevented) return
      if (pageRef.current === 'settings') {
        event.preventDefault()
        onBackRef.current()
        return
      }
      if (flowStore.getState().step === 'download' && !flowStore.getState().enqueuing) {
        event.preventDefault()
        flowStore.getState().back()
      }
    }
    window.addEventListener('keydown', onKeyDown)
    return () => {
      window.removeEventListener('keydown', onKeyDown)
    }
  }, [flowStore])

  useEffect(() => {
    const onAndroidBack = () => {
      if (pageRef.current === 'settings') {
        onBackRef.current()
        return
      }
      if (flowStore.getState().step !== 'input' && !flowStore.getState().enqueuing) {
        flowStore.getState().back()
      }
    }
    window.addEventListener('zownload:android-back', onAndroidBack)
    return () => {
      window.removeEventListener('zownload:android-back', onAndroidBack)
    }
  }, [flowStore])

  useEffect(() => {
    const applySharedUrl = (candidate?: string | null) => {
      const url = (candidate ?? window.__zownloadAndroid?.consumePendingSharedUrl?.())?.trim()
      if (!url) return
      if (pageRef.current === 'settings') onBackRef.current()
      flowStore.getState().receiveSharedUrl(url)
    }
    applySharedUrl()
    const onSharedUrl = (event: Event) => {
      const detail = event instanceof CustomEvent && typeof event.detail === 'string' ? event.detail : null
      applySharedUrl(detail)
    }
    window.addEventListener('zownload:shared-url', onSharedUrl)
    return () => {
      window.removeEventListener('zownload:shared-url', onSharedUrl)
    }
  }, [flowStore])

  return (
    <>
      <HeaderView locale={locale} onGoHome={handleGoHome} onToggleLocale={onToggleLocale} onOpenSettings={onOpenSettings} />
      <div hidden={page !== 'main'}>
        <ConnectedSyncAlerts locale={locale} flowStore={flowStore} />
        <AppShellView locale={locale} flowStore={flowStore}>
          <ConnectedMainSlot locale={locale} flowStore={flowStore} />
        </AppShellView>
      </div>
      {page === 'settings' && <SettingsShell locale={locale} onBack={onBack} flowStore={flowStore}
        onChangeLanguage={(language) => { if (language !== locale) onToggleLocale() }}
        isAndroid={isAndroid} pickFolder={pickFolder} openExternalUrl={openExternalUrl} />}
      <ConnectedCompletedToast locale={locale} flowStore={flowStore} />
      <ConnectedNotificationCard locale={locale} flowStore={flowStore} />
    </>
  )
}

export default function App() {
  const locale = useShellStore((state) => state.locale)
  const page = useShellStore((state) => state.page)
  const closeSettings = useShellStore((state) => state.closeSettings)
  const toggleLocale = useShellStore((state) => state.toggleLocale)
  const setLocale = useShellStore((state) => state.setLocale)
  const openSettings = useShellStore((state) => state.openSettings)
  const settings = useStore(appFlowStore, (state) => state.settings)
  const initialSettingsApplied = useRef(false)

  useEffect(() => {
    if (settings && !initialSettingsApplied.current) {
      initialSettingsApplied.current = true
      setLocale(settings.language)
    }
  }, [settings, setLocale])

  function changeLocale() {
    const previous = useShellStore.getState().locale
    const language = previous === 'en' ? 'es' : 'en'
    initialSettingsApplied.current = true
    toggleLocale()
    void appFlowStore.getState().saveSettings({ language }).then((saved) => {
      if (!saved && useShellStore.getState().locale === language) setLocale(previous)
    })
  }

  function returnToMain() {
    closeSettings()
    // The header stays mounted while Settings is open, so focus can return to its trigger.
    const trigger =
      document.querySelector<HTMLButtonElement>('header button[data-settings-trigger="true"]') ??
      document.querySelector<HTMLButtonElement>('header div:last-child button:last-of-type')
    trigger?.focus()
  }

  function goHome() {
    closeSettings()
    if (!appFlowStore.getState().enqueuing) {
      appFlowStore.getState().back()
    }
    if (typeof window !== 'undefined' && typeof window.scrollTo === 'function') {
      window.scrollTo({ top: 0 })
    }
  }

  return (
    <AppView
      locale={locale}
      page={page}
      onBack={returnToMain}
      onGoHome={goHome}
      onToggleLocale={changeLocale}
      onOpenSettings={openSettings}
    />
  )
}
