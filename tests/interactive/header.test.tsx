// SPDX-License-Identifier: GPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 zahidzta

import { render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { beforeEach, expect, test } from 'vitest'
import App from '../../src/App'
import { Header } from '../../src/components/Header'
import { useShellStore } from '../../src/state/shell'

beforeEach(() => useShellStore.setState({ locale: 'en', page: 'main' }))

test('language button switches the mounted header with keyboard and pointer input', async () => {
  const user = userEvent.setup()
  render(<Header />)

  const homeButton = screen.getByRole('button', { name: 'Go to home' })
  const switchToSpanish = screen.getByRole('button', { name: 'Switch to Spanish' })
  expect(screen.getByText('EN')).toBeTruthy()

  await user.tab()
  expect(document.activeElement).toBe(homeButton)
  await user.tab()
  expect(document.activeElement).toBe(switchToSpanish)
  await user.keyboard('{Enter}')

  const switchToEnglish = screen.getByRole('button', { name: 'Cambiar a inglés' })
  expect(screen.getByText('ES')).toBeTruthy()
  expect(screen.getByRole('button', { name: 'Configuración' })).toBeTruthy()

  await user.click(switchToEnglish)
  expect(screen.getByRole('button', { name: 'Switch to Spanish' })).toBeTruthy()
  expect(screen.getByText('EN')).toBeTruthy()
})

test('clicking the zownload header logo returns from Settings and Download preview to Input', async () => {
  const user = userEvent.setup()
  render(<App />)

  await user.click(screen.getByRole('button', { name: 'Settings' }))
  expect(screen.getAllByRole('heading', { name: 'Settings' }).length).toBeGreaterThan(0)
  await user.click(screen.getByRole('button', { name: 'Go to home' }))
  expect(screen.getByRole('textbox', { name: 'Enter URL' })).toBeTruthy()

  await user.type(screen.getByRole('textbox', { name: 'Enter URL' }), 'https://www.youtube.com/watch?v=uW13KuRrg1g')
  await user.click(screen.getByRole('button', { name: 'Convert' }))
  await waitFor(() => expect(screen.getByRole('button', { name: 'Download' })).toBeTruthy())
  await user.click(screen.getByRole('button', { name: 'Go to home' }))
  await waitFor(() => expect(screen.getByRole('textbox', { name: 'Enter URL' })).toBeTruthy())
})
