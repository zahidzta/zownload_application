// SPDX-License-Identifier: GPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 zahidzta

import { isTauri } from '@tauri-apps/api/core'
import { useEffect, useRef, useState, type MouseEvent } from 'react'
import { useStore } from 'zustand'
import type { Locale } from '../i18n'
import { t } from '../i18n'
import type { DownloadFlowStore } from './InputCard'
import { Button, IconButton } from './ui/Button'
import { Card } from './ui/Card'
import { Page } from './ui/Page'

export type FolderPicker = () => Promise<string | null>
export type ExternalUrlOpener = (url: string) => boolean | void | Promise<boolean | void>

const AUTHOR_GITHUB_URL = 'https://github.com/zahidzta'
const REPOSITORY_URL = 'https://github.com/zahidzta/zownload_application'
const APP_LICENSE = 'GPL-3.0-or-later'

function GitHubIcon() {
  return (
    <svg aria-hidden="true" viewBox="0 0 24 24" className="h-5 w-5 shrink-0 fill-current">
      <path
        fillRule="evenodd"
        clipRule="evenodd"
        d="M12 2C6.477 2 2 6.484 2 12.017c0 4.425 2.865 8.18 6.839 9.504.5.092.682-.217.682-.483 0-.237-.008-.868-.013-1.703-2.782.605-3.369-1.343-3.369-1.343-.454-1.158-1.11-1.466-1.11-1.466-.908-.62.069-.608.069-.608 1.003.07 1.53 1.032 1.53 1.032.892 1.53 2.341 1.088 2.91.832.092-.647.35-1.088.636-1.338-2.22-.253-4.555-1.113-4.555-4.951 0-1.093.39-1.988 1.029-2.688-.103-.253-.446-1.272.098-2.65 0 0 .84-.27 2.75 1.026A9.564 9.564 0 0 1 12 6.844a9.59 9.59 0 0 1 2.504.337c1.909-1.296 2.747-1.027 2.747-1.027.546 1.379.202 2.398.1 2.651.64.7 1.028 1.595 1.028 2.688 0 3.848-2.339 4.695-4.566 4.943.359.309.678.92.678 1.855 0 1.338-.012 2.419-.012 2.747 0 .268.18.58.688.482A10.02 10.02 0 0 0 22 12.017C22 6.484 17.522 2 12 2Z"
      />
    </svg>
  )
}

// A browser preview may render Settings without calling the native plugin.
async function pickDesktopFolder(): Promise<string | null> {
  const { open } = await import('@tauri-apps/plugin-dialog')
  return open({ directory: true, multiple: false })
}

async function pickAndroidFolder(): Promise<string | null> {
  const bridge = window.__zownloadAndroid
  if (!bridge || typeof bridge.pickDownloadFolder !== 'function') {
    throw new Error('Android folder picker unavailable')
  }
  return new Promise<string | null>((resolve, reject) => {
    const onPicked = (event: Event) => {
      window.removeEventListener('zownload:folder-picked', onPicked)
      const detail = (event as CustomEvent<{ uri?: string | null; error?: string | null }>).detail
      if (detail?.error) {
        reject(new Error(detail.error))
        return
      }
      resolve(detail?.uri ?? null)
    }
    window.addEventListener('zownload:folder-picked', onPicked)
    try {
      bridge.pickDownloadFolder!()
    } catch (error) {
      window.removeEventListener('zownload:folder-picked', onPicked)
      reject(error)
    }
  })
}

export function formatDownloadDir(downloadDir: string, locale: Locale): string {
  if (!downloadDir.startsWith('content://')) {
    return downloadDir
  }
  const treeMatch = /\/tree\/([^/?#]+)/.exec(downloadDir)
  if (!treeMatch) {
    return downloadDir
  }
  let decoded: string
  try {
    decoded = decodeURIComponent(treeMatch[1])
  } catch {
    decoded = treeMatch[1]
  }
  if (decoded.startsWith('primary:')) {
    const relative = decoded.slice('primary:'.length).replace(/^\/+/, '')
    return relative.length > 0 ? relative : t(locale, 'settings.internalStorage')
  }
  if (decoded.startsWith('raw:')) {
    const rawPath = decoded.slice('raw:'.length)
    return rawPath.replace(/^\/storage\/emulated\/0\/?/, '') || t(locale, 'settings.internalStorage')
  }
  if (decoded.startsWith('home:')) {
    const rest = decoded.slice('home:'.length).replace(/^\/+/, '')
    return rest.length > 0 ? `Documents/${rest}` : 'Documents'
  }
  const colon = decoded.indexOf(':')
  if (colon > 0) {
    const volume = decoded.slice(0, colon)
    const rest = decoded.slice(colon + 1).replace(/^\/+/, '')
    return rest.length > 0 ? `${volume}/${rest}` : volume
  }
  return decoded || downloadDir
}

interface SettingsShellProps {
  locale: Locale
  onBack: () => void
  onChangeLanguage: (locale: Locale) => void
  flowStore: DownloadFlowStore
  isAndroid?: boolean
  pickFolder?: FolderPicker
  openExternalUrl?: ExternalUrlOpener
}

const fieldClass = 'min-h-11 rounded-control border border-border bg-field px-3 text-body text-text-strong'
const actionClass = 'rounded-control border border-border px-stack text-body text-accent-text lg:px-3 lg:text-small'
const linkClass =
  'inline-flex min-h-11 items-center gap-2 rounded-control text-accent-text underline underline-offset-4 hover:text-text-strong focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-focus'

export function SettingsShell({ locale, onBack, onChangeLanguage, flowStore,
  isAndroid = /Android/i.test(typeof navigator === 'undefined' ? '' : navigator.userAgent),
  pickFolder = isAndroid ? pickAndroidFolder : pickDesktopFolder,
  openExternalUrl }: SettingsShellProps) {
  const backButton = useRef<HTMLButtonElement>(null)
  const settings = useStore(flowStore, (state) => state.settings)
  const engineInfo = useStore(flowStore, (state) => state.engineInfo)
  const engineBusy = useStore(flowStore, (state) => state.engineBusy)
  const engineError = useStore(flowStore, (state) => state.engineError)
  const appUpdateInfo = useStore(flowStore, (state) => state.appUpdateInfo)
  const appUpdateBusy = useStore(flowStore, (state) => state.appUpdateBusy)
  const appUpdateError = useStore(flowStore, (state) => state.appUpdateError)
  const actionError = useStore(flowStore, (state) => state.actionError)
  const [picking, setPicking] = useState(false)
  const [pickerError, setPickerError] = useState(false)
  const [linkError, setLinkError] = useState(false)

  useEffect(() => { backButton.current?.focus() }, [])

  const appVersion = typeof __APP_VERSION__ === 'string'
    ? __APP_VERSION__
    : (appUpdateInfo?.current ?? '0.0.4')

  async function handleDeveloperLink(url: string, event: MouseEvent<HTMLAnchorElement>) {
    setLinkError(false)
    if (openExternalUrl) {
      event.preventDefault()
      try {
        const opened = await openExternalUrl(url)
        if (opened === false) setLinkError(true)
      } catch {
        setLinkError(true)
      }
      return
    }
    if (isAndroid && typeof window !== 'undefined' && typeof window.__zownloadAndroid?.openExternalUrl === 'function') {
      event.preventDefault()
      try {
        if (!window.__zownloadAndroid.openExternalUrl(url)) {
          setLinkError(true)
        }
      } catch {
        setLinkError(true)
      }
      return
    }
    if (isTauri()) {
      event.preventDefault()
      // Rust's external_links::on_navigation plugin intercepts this allowlisted
      // URL, launches the system browser, and cancels WebView navigation.
      window.location.assign(url)
    }
  }

  async function selectFolder() {
    if (picking || !settings) return
    setPickerError(false)
    setPicking(true)
    try {
      const path = await pickFolder()
      if (path !== null) await flowStore.getState().saveSettings({ downloadDir: path })
    } catch {
      setPickerError(true)
    } finally {
      setPicking(false)
    }
  }

  return (
    <Page title={t(locale, 'settings.title')} headingClassName="sr-only"
      className="mx-auto w-full max-w-[75rem] px-shell-inline pt-card pb-shell lg:pt-shell xl:px-0">
      <Card title={t(locale, 'settings.title')}
        className="mx-auto grid w-full max-w-[42rem] grid-cols-[2.75rem_minmax(0,1fr)] items-center gap-x-2 rounded-card border border-border bg-card p-4 lg:p-card"
        headingClassName="col-start-2 row-start-1 text-card-title font-medium text-text-strong">
        <IconButton ref={backButton} label={t(locale, 'navigation.back')} onClick={onBack}
          icon={<svg viewBox="0 0 24 24" className="size-5 fill-none stroke-current stroke-2">
            <path d="m12 5-7 7 7 7M5 12h14" strokeLinecap="round" strokeLinejoin="round" />
          </svg>}
          className="col-start-1 row-start-1 rounded-control text-text hover:text-text-strong" />
        <div className="col-span-2 mt-section space-y-section border-t border-border pt-section lg:mt-stack lg:space-y-stack lg:pt-stack">
          {actionError && <p role="alert" className="text-small text-danger">{t(locale, 'activity.actionError')}</p>}
          <div className="flex flex-col gap-compact">
            <label htmlFor="settings-language" className="font-medium text-text-strong">{t(locale, 'settings.language')}</label>
            <select id="settings-language" className={fieldClass} value={settings?.language ?? locale}
              disabled={!settings} onChange={(event) => { onChangeLanguage(event.target.value as Locale) }}>
              <option value="en">{t(locale, 'header.english')}</option>
              <option value="es">{t(locale, 'header.spanish')}</option>
            </select>
          </div>
          <label className="flex min-h-11 items-center gap-stack text-text-strong">
            <input type="checkbox" checked={settings?.zipPlaylists ?? false} disabled={!settings}
              onChange={(event) => { void flowStore.getState().saveSettings({ zipPlaylists: event.target.checked }) }}
              className="h-5 w-5 shrink-0 accent-primary" />
            <span>{t(locale, 'settings.zipPlaylists')}</span>
          </label>
          <section aria-labelledby="settings-folder-heading" className="space-y-compact">
            <h3 id="settings-folder-heading" className="font-medium text-text-strong">{t(locale, 'settings.downloadFolder')}</h3>
            <p className="break-all text-small" aria-live="polite">
              {settings?.downloadDir ? formatDownloadDir(settings.downloadDir, locale) : t(locale, 'settings.systemDownloads')}
            </p>
            <div className="flex flex-wrap gap-compact">
              <Button label={picking ? t(locale, 'settings.choosingFolder') : t(locale, 'settings.chooseFolder')}
                disabled={!settings || picking} onClick={() => { void selectFolder() }} className={actionClass} />
              {settings?.downloadDir && <Button label={t(locale, 'settings.useSystemDownloads')}
                disabled={picking} onClick={() => { void flowStore.getState().saveSettings({ downloadDir: null }) }} className={actionClass} />}
            </div>
            {pickerError && <p role="alert" className="text-small text-danger">{t(locale, 'settings.folderError')}</p>}
          </section>
          <section aria-labelledby="settings-engine-heading" className="space-y-compact border-t border-border pt-section lg:pt-stack">
            <h3 id="settings-engine-heading" className="font-medium text-text-strong">{t(locale, 'settings.engineTitle')}</h3>
            <p className="text-small">{t(locale, 'settings.engineDescription')}</p>
            <div className="flex flex-wrap gap-compact">
              <Button label={engineBusy === 'checking' ? t(locale, 'settings.checking') : t(locale, 'settings.checkEngine')}
                disabled={engineBusy !== null} onClick={() => { void flowStore.getState().checkEngineUpdate() }} className={actionClass} />
              <Button label={engineBusy === 'updating' ? t(locale, 'settings.updating')
                : engineInfo?.failedVersion && engineInfo.manualRetryAvailable
                  ? t(locale, 'settings.retryEngine') : t(locale, 'settings.updateEngine')}
                disabled={engineBusy !== null || (engineInfo?.failedVersion !== undefined && !engineInfo.manualRetryAvailable)}
                onClick={() => { void flowStore.getState().updateEngine() }} className={actionClass} />
            </div>
            {engineInfo && <p role="status" className="text-small">
              {engineError ? t(locale, 'settings.engineFailed')
                : engineInfo.outcome === 'updated' ? t(locale, 'settings.engineUpdated')
                  : engineInfo.outcome === 'pending' || engineInfo.pendingVersion ? t(locale, 'settings.enginePending')
                    : engineInfo.outcome === 'failed' || engineInfo.failedVersion ? engineInfo.manualRetryAvailable
                      ? t(locale, 'settings.engineRetryAvailable') : t(locale, 'settings.engineRetryUsed')
                      : engineInfo.outcome === 'reverted' || engineInfo.revertedVersion ? t(locale, 'settings.engineReverted')
                        : engineInfo.outcome === 'available' || engineInfo.updateAvailable
                          ? t(locale, 'settings.engineAvailable') : t(locale, 'settings.engineCurrent')}
              {' '}{engineInfo.revertedVersion && <>{engineInfo.revertedVersion} → </>}
              {engineInfo.failedVersion && <>{engineInfo.failedVersion} · </>}
              {engineInfo.pendingVersion ?? engineInfo.current}
              {engineInfo.updateAvailable && !engineInfo.failedVersion ? ` → ${engineInfo.latest}` : ''}
            </p>}
            {engineError && <p role="alert" className="text-small text-danger">{t(locale, `errors.${engineError.code}`)}</p>}
          </section>
          <section aria-labelledby="settings-app-heading" className="space-y-compact border-t border-border pt-section lg:pt-stack">
            <h3 id="settings-app-heading" className="font-medium text-text-strong">{t(locale, 'settings.appUpdates')}</h3>
            <p className="text-small">{t(locale, 'settings.appUpdatesDescription')}</p>
            {appUpdateInfo && <p role="status" className="text-small">
              {appUpdateInfo.error ? t(locale, 'settings.appUpdateCheckFailed')
                : appUpdateInfo.updateAvailable ? t(locale, 'settings.appUpdateAvailable')
                  : t(locale, 'settings.appUpToDate')}
              {appUpdateInfo.latest ? ` ${appUpdateInfo.current} → ${appUpdateInfo.latest}` : ''}
            </p>}
            {appUpdateError && (!isAndroid || !appUpdateInfo?.error) && <p role="alert" className="text-small text-danger">
              {t(locale, isAndroid ? 'settings.appUpdateOpenFailed' : 'settings.appUpdateFailed')}
            </p>}
            {appUpdateInfo?.updateAvailable && <Button
              label={appUpdateBusy
                ? t(locale, isAndroid ? 'settings.openingApkLink' : 'settings.appUpdateInstalling')
                : t(locale, isAndroid ? 'settings.downloadNewApk' : 'settings.updateApp')}
              disabled={appUpdateBusy} onClick={() => { void flowStore.getState().installAppUpdate() }} className={actionClass} />}
          </section>
          <section aria-labelledby="settings-developer-heading" className="space-y-compact border-t border-border pt-section lg:pt-stack">
            <h3 id="settings-developer-heading" className="font-medium text-text-strong">{t(locale, 'settings.developer')}</h3>
            <p className="text-small">{t(locale, 'settings.developerOpenSource')}</p>
            <dl className="space-y-compact text-small">
              <div className="flex flex-wrap items-center gap-x-3 gap-y-1">
                <dt className="min-w-24 font-medium text-text-strong">{t(locale, 'settings.developerAuthorLabel')}</dt>
                <dd>
                  <a href={AUTHOR_GITHUB_URL} target="_blank" rel="noopener noreferrer"
                    onClick={(event) => { void handleDeveloperLink(AUTHOR_GITHUB_URL, event) }}
                    className={linkClass}>
                    <GitHubIcon />
                    <span>zahidzta</span>
                  </a>
                </dd>
              </div>
              <div className="flex flex-wrap items-center gap-x-3 gap-y-1">
                <dt className="min-w-24 font-medium text-text-strong">{t(locale, 'settings.developerVersionLabel')}</dt>
                <dd className="text-text-strong">{appVersion}</dd>
              </div>
              <div className="flex flex-wrap items-center gap-x-3 gap-y-1">
                <dt className="min-w-24 font-medium text-text-strong">{t(locale, 'settings.developerLicenseLabel')}</dt>
                <dd className="text-text-strong">{APP_LICENSE}</dd>
              </div>
              <div className="flex flex-wrap items-center gap-x-3 gap-y-1">
                <dt className="min-w-24 font-medium text-text-strong">{t(locale, 'settings.developerRepositoryLabel')}</dt>
                <dd className="min-w-0">
                  <a href={REPOSITORY_URL} target="_blank" rel="noopener noreferrer"
                    onClick={(event) => { void handleDeveloperLink(REPOSITORY_URL, event) }}
                    className={`${linkClass} break-all`}>
                    {REPOSITORY_URL}
                  </a>
                </dd>
              </div>
            </dl>
            {linkError && <p role="alert" className="text-small text-danger">{t(locale, 'settings.developerOpenLinkFailed')}</p>}
          </section>
        </div>
      </Card>
    </Page>
  )
}
