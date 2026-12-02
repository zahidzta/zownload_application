// SPDX-License-Identifier: GPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 zahidzta

import { memo, useCallback, useEffect, useRef } from 'react'
import type { HistoryEntry } from '../../shared/contract'
import type { Locale } from '../i18n'
import { t } from '../i18n'
import { IconButton } from './ui/Button'
import { Card } from './ui/Card'

interface HistoryCardProps {
  locale: Locale
  entries: HistoryEntry[]
  busyId?: number | 'clear' | null
  onRedownload?: (id: number) => void
  onDelete?: (id: number) => void
  onClear?: () => void
}

function TrashIcon() {
  return (
    <svg className="size-[19px] lg:size-[17px]" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8"
      strokeLinecap="round" strokeLinejoin="round" focusable="false" aria-hidden="true">
      <path d="M4 7h16M9 7V4h6v3m3 0-1 13H7L6 7m4 4v6m4-6v6" />
    </svg>
  )
}

function ReloadIcon() {
  return (
    <svg className="size-[19px] lg:size-[17px]" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8"
      strokeLinecap="round" strokeLinejoin="round" focusable="false" aria-hidden="true">
      <path d="M21 12a9 9 0 1 1-2.64-6.36L21 8" />
      <path d="M21 3v5h-5" />
    </svg>
  )
}

interface HistoryRowProps {
  entry: HistoryEntry
  locale: Locale
  busy: boolean
  onRedownload?: (id: number) => void
  onDelete?: (id: number) => void
}

const HistoryRow = memo(function HistoryRow({ entry, locale, busy, onRedownload, onDelete }: HistoryRowProps) {
  const title = entry.title ?? entry.request.url
  return (
    <li className="flex min-w-0 flex-wrap items-center gap-x-3 gap-y-1 rounded-control border border-border px-3 py-2 lg:gap-x-2 lg:px-2.5 lg:py-1.5">
      <div className="min-w-0 flex-1">
        <p className="m-0 wrap-break-word text-body text-text-strong lg:text-small">{title}</p>
        <p className="m-0 text-small text-text">
          {entry.request.isPlaylist ? t(locale, 'history.playlist') : entry.request.format.toUpperCase()}
        </p>
      </div>
      <div className="flex shrink-0 items-center gap-1 lg:gap-0.5">
        <IconButton label={t(locale, 'history.redownload')} title={t(locale, 'history.redownload')}
          icon={<ReloadIcon />} onClick={() => onRedownload?.(entry.id)}
          disabled={busy || !onRedownload} className="text-accent-text hover:text-text-strong" />
        <IconButton label={t(locale, 'history.delete').replace('{title}', title)} icon={<TrashIcon />}
          onClick={() => onDelete?.(entry.id)}
          disabled={busy || !onDelete} className="text-text hover:text-danger" />
      </div>
    </li>
  )
})

export const HistoryCard = memo(function HistoryCard({ locale, entries, busyId = null, onRedownload, onDelete, onClear }: HistoryCardProps) {
  const cardRef = useRef<HTMLElement>(null)
  const removedId = useRef<number | 'clear' | null>(null)
  const onDeleteRef = useRef(onDelete)
  onDeleteRef.current = onDelete

  useEffect(() => {
    if (removedId.current === 'clear' && entries.length === 0 ||
        typeof removedId.current === 'number' && !entries.some((entry) => entry.id === removedId.current)) {
      cardRef.current?.focus()
      removedId.current = null
    }
  }, [entries])

  const handleDelete = useCallback((id: number) => {
    removedId.current = id
    onDeleteRef.current?.(id)
  }, [])

  const busy = busyId !== null
  const deleteHandler = onDelete ? handleDelete : undefined

  return (
    <Card ref={cardRef} title={t(locale, 'history.title')} tabIndex={-1}
      className="relative rounded-card border border-border bg-card p-4 lg:min-h-[5rem] lg:p-3.5"
      headingClassName="pr-11 text-card-title font-medium text-text">
      {entries.length > 0 && (
        <IconButton label={t(locale, 'history.clear')} icon={<TrashIcon />}
          onClick={() => { removedId.current = 'clear'; onClear?.() }}
          disabled={busy || !onClear}
          className="absolute top-2.5 right-2.5 text-text hover:text-text-strong lg:top-2 lg:right-2" />
      )}
      {entries.length === 0 ? (
        <p className="mt-stack mb-0 text-body text-text lg:mt-3 lg:text-small">{t(locale, 'history.empty')}</p>
      ) : (
        <ul className="mt-4 mb-0 space-y-3 p-0 lg:mt-3 lg:space-y-2">
          {entries.map((entry) => (
            <HistoryRow key={entry.id} entry={entry} locale={locale} busy={busy}
              onRedownload={onRedownload} onDelete={deleteHandler} />
          ))}
        </ul>
      )}
    </Card>
  )
})
