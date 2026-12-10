// SPDX-License-Identifier: GPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 zahidzta

import type { QueueItem } from '../../shared/contract'
import type { Locale } from '../i18n'
import { t } from '../i18n'
import { Card } from './ui/Card'
import { Button } from './ui/Button'
import { memo, useCallback, useEffect, useRef } from 'react'

interface QueueCardProps {
  locale: Locale
  items: QueueItem[]
  busyId?: string | null
  onPause?: (id: string) => void
  onResume?: (id: string) => void
  onCancel?: (id: string) => void
}

function percent(value: number): number {
  return Math.max(0, Math.min(100, Math.round(value)))
}

function ProgressBar({ value, label }: { value: number; label: string }) {
  const current = percent(value)
  return (
    <div role="progressbar" aria-label={label} aria-valuemin={0} aria-valuemax={100} aria-valuenow={current}
      className="queue-progress mt-2 h-2.5 overflow-hidden rounded-full bg-border lg:mt-1.5 lg:h-2">
      <div className="h-full rounded-full bg-primary" style={{ width: `${current}%` }} />
    </div>
  )
}

interface QueueRowProps {
  item: QueueItem
  locale: Locale
  busy: boolean
  onPause?: (id: string) => void
  onResume?: (id: string) => void
  onCancel?: (id: string) => void
}

const QueueRow = memo(function QueueRow({ item, locale, busy, onPause, onResume, onCancel }: QueueRowProps) {
  const title = item.title ?? item.request.url
  const paused = item.status === 'paused'
  const canPause = item.status === 'downloading'
  const canResume = paused
  const progress = item.progress
  const value = progress.kind === 'single' ? progress.percent : progress.currentPercent
  const displayStatus =
    item.status === 'downloading' && percent(value) >= 100
      ? 'postProcessing'
      : item.status
  const statusKey = `queue.${displayStatus}` as const
  const showSpinner =
    displayStatus === 'analyzing' ||
    displayStatus === 'postProcessing' ||
    displayStatus === 'packaging'
  return (
    <li className="min-w-0 list-none border-t border-border pt-3 first:border-t-0 first:pt-0 lg:pt-2.5">
      <p className="m-0 min-w-0 wrap-break-word text-body font-medium text-text-strong lg:text-small">{title}</p>
      <div className="mt-1 flex min-w-0 flex-wrap items-center justify-between gap-x-2 text-small">
        <span className={paused ? 'font-medium text-text-strong' : 'inline-flex items-center gap-1.5 text-text'}>
          {t(locale, statusKey)}
          {showSpinner && (
            <span
              aria-hidden="true"
              data-analyzing-spinner={displayStatus === 'analyzing' ? 'true' : undefined}
              data-status-spinner="true"
              className="inline-block size-3.5 shrink-0 animate-spin rounded-full border-2 border-[rgba(80,162,255,0.3)] border-t-accent-text"
            />
          )}
        </span>
        <span className="font-medium text-text-strong">
          {progress.kind === 'single' ? `${percent(progress.percent)}%` : `${progress.done}/${progress.total}`}
        </span>
      </div>
      {progress.kind === 'playlist' && progress.currentTitle && !paused && (
        <p className="mt-1 mb-0 truncate text-small text-text" title={progress.currentTitle}>{progress.currentTitle}</p>
      )}
      {progress.kind === 'playlist' && progress.failed > 0 && (
        <p className="mt-1 mb-0 text-small text-text">
          {t(locale, 'queue.failureSummary').replace('{done}', String(progress.done)).replace('{failed}', String(progress.failed))}
        </p>
      )}
      {!paused && <ProgressBar value={value} label={t(locale, 'queue.progressFor').replace('{title}', title)} />}
      <div className="mt-2 flex flex-wrap items-center justify-end gap-x-3 gap-y-1 lg:mt-1 lg:gap-x-2">
        <Button label={canResume ? t(locale, 'queue.continue') : t(locale, 'queue.stop')}
          onClick={() => { if (canResume) onResume?.(item.id); else onPause?.(item.id) }}
          disabled={busy || (!canPause && !canResume) || (canPause && !onPause) || (canResume && !onResume)}
          className="px-2 text-small text-accent-text" />
        <Button label={t(locale, 'queue.cancel')} onClick={() => onCancel?.(item.id)}
          disabled={busy || !onCancel} className="px-2 text-small text-danger" />
      </div>
    </li>
  )
})

export const QueueCard = memo(function QueueCard({ locale, items, busyId = null, onPause, onResume, onCancel }: QueueCardProps) {
  const cardRef = useRef<HTMLElement>(null)
  const cancelledId = useRef<string | null>(null)
  const onCancelRef = useRef(onCancel)
  onCancelRef.current = onCancel

  useEffect(() => {
    if (cancelledId.current && !items.some((item) => item.id === cancelledId.current)) {
      cardRef.current?.focus()
      cancelledId.current = null
    }
  }, [items])

  const handleCancel = useCallback((id: string) => {
    cancelledId.current = id
    onCancelRef.current?.(id)
  }, [])

  const busy = busyId !== null
  const cancelHandler = onCancel ? handleCancel : undefined

  return (
    <Card ref={cardRef} title={t(locale, 'queue.title')} tabIndex={-1}
      className="rounded-card border border-border bg-card p-4 lg:min-h-[4.75rem] lg:p-3.5"
      headingClassName="text-card-title font-medium text-text">
      {items.length === 0 ? <p className="mt-2 mb-0 text-body text-text lg:text-small">{t(locale, 'queue.empty')}</p> : (
        <ul className="mt-3 mb-0 space-y-4 p-0 lg:mt-2.5 lg:space-y-3">
          {items.map((item) => (
            <QueueRow key={item.id} item={item} locale={locale} busy={busy}
              onPause={onPause} onResume={onResume} onCancel={cancelHandler} />
          ))}
        </ul>
      )}
    </Card>
  )
})
