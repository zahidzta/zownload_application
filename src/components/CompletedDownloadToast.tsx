// SPDX-License-Identifier: GPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 zahidzta

import { memo } from 'react'
import type { Locale } from '../i18n'
import { t } from '../i18n'
import type { CompletedDownloadNotice } from '../state/downloadFlow'

interface CompletedDownloadToastProps {
  locale: Locale
  notice: CompletedDownloadNotice | null
}

export const CompletedDownloadToast = memo(function CompletedDownloadToast({ locale, notice }: CompletedDownloadToastProps) {
  if (!notice) return null
  const title = notice.title?.trim() || t(locale, 'notifications.untitled')

  return (
    <div
      role="status"
      aria-live="polite"
      className="completed-toast flex items-start gap-2.5 rounded-control border border-selection-border px-3.5 py-2.5 text-accent-text"
    >
      <svg
        aria-hidden="true"
        viewBox="0 0 24 24"
        className="mt-0.5 size-4 shrink-0 fill-none stroke-current stroke-2 text-accent-text"
      >
        <path d="M20 6 9 17l-5-5" strokeLinecap="round" strokeLinejoin="round" />
      </svg>
      <div className="min-w-0 flex-1">
        <p className="m-0 text-small font-semibold text-accent-text">{t(locale, 'notifications.completedTitle')}</p>
        <p className="mt-0.5 mb-0 truncate text-small text-text-strong">{title}</p>
      </div>
    </div>
  )
})
