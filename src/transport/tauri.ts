// SPDX-License-Identifier: GPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 zahidzta

import { emit } from '@tauri-apps/api/event'
import { call, on } from '../../shared/contract'
import type { AppTransport } from './types'

/** Production adapter. The contract helpers own Tauri invoke/listen details. */
export const tauriTransport: AppTransport = {
  call,
  on,
  cancelAnalysis: () => {
    void emit('analysis:cancel').catch(() => {})
  },
}
