// SPDX-License-Identifier: GPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 zahidzta

import { useCallback, type ReactNode } from 'react'
import { useStore } from 'zustand'
import type { QueueItem } from '../../shared/contract'
import type { Locale } from '../i18n'
import { Header } from './Header'
import type { DownloadFlowStore } from './InputCard'
import { Page } from './ui/Page'
import { t } from '../i18n'
import { useShellStore } from '../state/shell'
import { QueueCard } from './QueueCard'
import { HistoryCard } from './HistoryCard'
import type { HistoryEntry } from '../../shared/contract'

interface AppShellProps {
  children: ReactNode
  flowStore?: DownloadFlowStore
  queueItems?: QueueItem[]
  queueActionId?: string | null
  onPause?: (id: string) => void
  onResume?: (id: string) => void
  onCancel?: (id: string) => void
  historyEntries?: HistoryEntry[]
  historyActionId?: number | 'clear' | null
  onRedownload?: (id: number) => void
  onDeleteHistory?: (id: number) => void
  onClearHistory?: () => void
}

export function ConnectedQueueCard({ locale, flowStore }: { locale: Locale; flowStore: DownloadFlowStore }) {
  const queueItems = useStore(flowStore, (state) => state.queueItems)
  const queueActionId = useStore(flowStore, (state) => state.queueActionId)
  const onPause = useCallback((id: string) => { void flowStore.getState().pauseQueueItem(id) }, [flowStore])
  const onResume = useCallback((id: string) => { void flowStore.getState().resumeQueueItem(id) }, [flowStore])
  const onCancel = useCallback((id: string) => { void flowStore.getState().cancelQueueItem(id) }, [flowStore])
  return <QueueCard locale={locale} items={queueItems} busyId={queueActionId}
    onPause={onPause} onResume={onResume} onCancel={onCancel} />
}

export function ConnectedHistoryCard({ locale, flowStore }: { locale: Locale; flowStore: DownloadFlowStore }) {
  const historyEntries = useStore(flowStore, (state) => state.historyEntries)
  const historyActionId = useStore(flowStore, (state) => state.historyActionId)
  const onRedownload = useCallback((id: number) => { void flowStore.getState().redownload(id) }, [flowStore])
  const onDelete = useCallback((id: number) => { void flowStore.getState().deleteHistoryEntry(id) }, [flowStore])
  const onClear = useCallback(() => { void flowStore.getState().clearHistory() }, [flowStore])
  return <HistoryCard locale={locale} entries={historyEntries} busyId={historyActionId}
    onRedownload={onRedownload} onDelete={onDelete} onClear={onClear} />
}

export function AppShell({ children }: AppShellProps) {
  const locale = useShellStore((state) => state.locale)

  return (
    <>
      <Header />
      <AppShellView locale={locale}>{children}</AppShellView>
    </>
  )
}

export function AppShellView({ locale, children, flowStore, queueItems = [], queueActionId, onPause, onResume, onCancel,
  historyEntries = [], historyActionId, onRedownload, onDeleteHistory, onClearHistory }: AppShellProps & { locale: Locale }) {
  return (
    <Page
        title={t(locale, 'input.title')}
        headingClassName="sr-only"
        className="mx-auto grid w-full max-w-[86.25rem] grid-cols-1 gap-section px-shell-inline pt-card pb-shell lg:grid-cols-[minmax(0,2fr)_minmax(0,1fr)] lg:gap-card lg:pt-shell xl:px-0"
      >
        <div className="app-shell-main min-w-0 lg:col-start-1">{children}</div>
        <div className="flex min-w-0 flex-col gap-stack lg:col-start-2 lg:gap-5">
          {flowStore ? (
            <>
              <ConnectedQueueCard locale={locale} flowStore={flowStore} />
              <ConnectedHistoryCard locale={locale} flowStore={flowStore} />
            </>
          ) : (
            <>
              <QueueCard locale={locale} items={queueItems} busyId={queueActionId}
                onPause={onPause} onResume={onResume} onCancel={onCancel} />
              <HistoryCard locale={locale} entries={historyEntries} busyId={historyActionId}
                onRedownload={onRedownload} onDelete={onDeleteHistory} onClear={onClearHistory} />
            </>
          )}
        </div>
    </Page>
  )
}
