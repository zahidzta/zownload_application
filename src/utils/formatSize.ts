// SPDX-License-Identifier: GPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 zahidzta

import type { Locale } from '../i18n'

/**
 * Formats an approximate byte count into `~X.X GB`, `~X.X MB`, or `~X KB`
 * using decimal SI units matching the existing UI fixtures.
 */
export function formatApproximateBytes(bytes: number, locale: Locale): string | null {
  if (!Number.isFinite(bytes) || bytes <= 0) return null
  if (bytes >= 1_000_000_000) {
    const amount = new Intl.NumberFormat(locale, {
      minimumFractionDigits: 1,
      maximumFractionDigits: 1,
    }).format(bytes / 1_000_000_000)
    return `~${amount} GB`
  }
  if (bytes >= 100_000) {
    const amount = new Intl.NumberFormat(locale, {
      minimumFractionDigits: 1,
      maximumFractionDigits: 1,
    }).format(bytes / 1_000_000)
    return `~${amount} MB`
  }
  const amount = new Intl.NumberFormat(locale, {
    maximumFractionDigits: 0,
  }).format(Math.max(1, Math.round(bytes / 1_000)))
  return `~${amount} KB`
}
