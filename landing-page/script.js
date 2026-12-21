// SPDX-License-Identifier: GPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 zahidzta

'use strict'

const DEMO_DEFAULT_URL = 'https://youtu.be/aVOyQNNmw-A'
const DEMO_DEFAULT_VIDEO_ID = 'aVOyQNNmw-A'

const I18N = {
  es: {
    'skip': 'Saltar al contenido',
    'lang.switch': 'Cambiar a inglés',
    'title': 'zownload · Descarga MP3 y MP4 desde casi cualquier web',
    'meta.desc': 'Descarga MP3 y MP4 desde Spotify, YouTube, SoundCloud y cientos de sitios, con letras sincronizadas incrustadas. Gratis, de código abierto, sin cuentas. Windows, Linux, Android y CLI.',
    'nav.features': 'Características',
    'nav.how': 'Cómo funciona',
    'nav.downloads': 'Descargas',
    'hero.eyebrow': 'Descargador de MP3 y MP4',
    'hero.h1a': 'Pega un enlace.',
    'hero.h1b': '<strong>Zownload</strong> hace el resto.',
    'hero.sub': 'MP3 o MP4 desde Spotify, YouTube, SoundCloud y cientos de sitios. Una sola URL descarga playlists completas con metadatos, carátulas y letras sincronizadas incrustadas. Gratis, de código abierto, sin cuentas.',
    'hero.cta': 'Descargar Zownload',
    'hero.code': 'Ver el código',
    'hero.platformsLabel': 'Plataformas compatibles',
    'platforms.soon': 'Próximamente',
    'demo.title': 'Descargar',
    'demo.urlLabel': 'Introduce la URL',
    'demo.formatLabel': 'Formato',
    'demo.mp3': 'MP3 (Audio)',
    'demo.mp4': 'MP4 (Video)',
    'demo.convert': 'Convertir',
    'demo.analyzing': 'Analizando',
    'demo.errorEmpty': 'Introduce una URL.',
    'demo.ready': 'Análisis completado.',
    'demo.reset': 'Vista restaurada.',
    'demo.caption': 'Demo interactiva de la interfaz real.',
    'demo.author': 'Autor',
    'demo.duration': 'Duración',
    'demo.site': 'Sitio',
    'demo.quality': 'Calidad',
    'demo.max': 'Máximo solicitado',
    'demo.resolution': 'Resolución de video',
    'demo.download': 'Descargar',
    'demo.back': 'Volver',
    'demo.youtubeTitle': 'Video de YouTube',
    'demo.playlistTitle': 'Playlist detectada',
    'demo.genericTitle': 'Contenido detectado',
    'demo.unknownAuthor': 'Creador original',
    'demo.playlistDuration': 'Varios elementos',
    'demo.defaultSite': 'Sitio compatible',
    'features.eyebrow': 'Qué incluye',
    'features.title': 'Hecho para descargar sin fricción',
    'features.f1.t': 'Playlists completas',
    'features.f1.d': 'Una sola URL descarga la lista entera, una tras otra.',
    'features.f2.t': 'Cola con control total',
    'features.f2.d': 'Pausa, continúa o cancela. Progreso visible por elemento.',
    'features.f3.t': 'Historial con redescarga',
    'features.f3.d': 'Vuelve a descargar cualquier cosa con un clic.',
    'features.f4.t': 'Metadatos y carátulas',
    'features.f4.d': 'Título, autor, miniatura y álbum incrustados en cada archivo.',
    'features.f5.t': 'ZIP o archivo por archivo',
    'features.f5.d': 'Playlists empaquetadas en un .zip o descargadas individualmente.',
    'features.f6.t': 'Motor local, sin servidores',
    'features.f6.d': 'yt-dlp y ffmpeg viven en tu equipo. Nada pasa por cuentas ni nubes.',
    'features.f7.t': 'Inglés y español',
    'features.f7.d': 'Toda la interfaz en tu idioma.',
    'features.f8.t': 'Letras sincronizadas',
    'features.f8.d': 'Descarga e incrusta automáticamente letras sincronizadas dentro de cada MP3 de Spotify, YouTube, YouTube Music y SoundCloud.',
    'steps.eyebrow': 'Cómo funciona',
    'steps.title': 'Tres pasos',
    'steps.s1.t': 'Pega la URL',
    'steps.s1.d': 'De un video o de una playlist, de cualquier sitio compatible.',
    'steps.s2.t': 'Elige el formato',
    'steps.s2.d': 'MP3 o MP4, y la calidad que prefieras.',
    'steps.s3.t': 'Descarga',
    'steps.s3.d': 'Zownload gestiona la cola, los metadatos, las letras y el archivo final.',
    'steps.showcaseBadge': 'En acción',
    'steps.showcaseAlt': 'Vista previa de Zownload descargando contenido paso a paso',
    'steps.showcaseCaption': 'Flujo real de uso: analiza un enlace, elige formato y descarga en segundos.',
    'downloads.eyebrow': 'Descargas',
    'downloads.title': 'Descargar Zownload',
    'downloads.sub': 'Distribuido oficialmente a través de GitHub Releases (v1.2.0). Descarga directa en un clic o abre la guía visual de instalación.',
    'downloads.os': 'Tu sistema',
    'downloads.guide': 'Ver tutorial',
    'downloads.win.name': 'Windows',
    'downloads.win.note': 'x64 · v1.2.0',
    'downloads.linux.name': 'Linux',
    'downloads.linux.note': 'x64 · v1.2.0',
    'downloads.linux.portable': 'Portable',
    'downloads.android.name': 'Android',
    'downloads.android.note': 'arm64-v8a · v1.2.0',
    'downloads.android.desc': 'Descarga directa del paquete APK para dispositivos Android ARM64.',
    'downloads.mac.name': 'macOS',
    'downloads.mac.note': 'Apple Silicon · Intel',
    'downloads.mac.badge': 'Colabora',
    'downloads.mac.desc': '¿Usas Mac? Buscamos colaboradores para compilar, probar y validar la versión de macOS. ¡Toda ayuda es bienvenida!',
    'downloads.mac.btn': 'Colaborar en GitHub',
    'downloads.cli.name': 'CLI (Terminal)',
    'downloads.cli.note': 'Windows · Linux · macOS · v1.2.0',
    'downloads.cli.badge': 'Disponible',
    'downloads.cli.desc': 'El mismo motor local en tu terminal con menús con flechas y barra de progreso.',
    'downloads.cli.usageBtn': 'Cómo usar el CLI',
    'downloads.cli.binBtn': 'Binarios',
    'cli.title': 'Cómo usar Zownload CLI',
    'cli.sub': 'Navega las opciones con las flechas del teclado y presiona Enter. En playlists elige guardar en carpeta o archivo .zip.',
    'cli.firstRun': 'Primera ejecución: la primera vez que ejecutas zownload, descarga automáticamente los componentes locales necesarios (yt-dlp y ffmpeg) una sola vez. Después inicia al instante.',
    'cli.c1.t': 'Modo interactivo completo',
    'cli.c1.d': 'Pide la URL, analiza el enlace y te deja elegir formato y calidad con las flechas.',
    'cli.c2.t': 'Analizar URL directamente',
    'cli.c2.d': 'Analiza de inmediato y pregunta formato, calidad y salida .zip en playlists.',
    'cli.c3.t': 'Elegir audio o video directo',
    'cli.c3.d': 'Usa audio o video como segundo argumento para pedir solo la calidad.',
    'cli.c4.t': 'Carpeta de salida y motor',
    'cli.c4.d': 'Por defecto guarda en la carpeta actual. Usa zownload engine status|install|update para gestionar el motor.',
    'winSecurity.title': 'Nota para Windows 11: Control inteligente de aplicaciones',
    'winSecurity.reason': 'Zownload todavía no cuenta con un certificado digital de firma de código, por lo que el Control inteligente de aplicaciones de Windows 11 puede bloquear el instalador o zownload.exe (CLI).',
    'winSecurity.steps': 'Para permitirlo, desactívalo en: Seguridad de Windows → Control de aplicaciones y navegador → Configuración de Control inteligente de aplicaciones → Desactivado.',
    'copy.btn': 'Copiar',
    'copy.done': 'Copiado',
    'trust.text': 'Tu equipo hace el trabajo. Nada sale de él.',
    'trust.sub': 'El motor yt-dlp + ffmpeg se ejecuta localmente. Sin servidores, sin cuentas, sin seguimiento.',
    'trust.link': 'Leer el código',
    'footer.made': 'Hecho con Tauri, React, TypeScript y Rust',
    'footer.releases': 'GitHub Releases',
    'guide.close': 'Cerrar tutorial',
  },
  en: {
    'skip': 'Skip to content',
    'lang.switch': 'Switch to Spanish',
    'title': 'zownload · Download MP3 and MP4 from almost any site',
    'meta.desc': 'Download MP3 and MP4 from Spotify, YouTube, SoundCloud, and hundreds of sites, with embedded synced lyrics. Free, open source, no accounts. Windows, Linux, Android and CLI.',
    'nav.features': 'Features',
    'nav.how': 'How it works',
    'nav.downloads': 'Downloads',
    'hero.eyebrow': 'MP3 & MP4 downloader',
    'hero.h1a': 'Paste a link.',
    'hero.h1b': '<strong>Zownload</strong> does the rest.',
    'hero.sub': 'MP3 or MP4 from Spotify, YouTube, SoundCloud, and hundreds of sites. One URL downloads whole playlists with metadata, artwork, and embedded synced lyrics. Free, open source, no accounts.',
    'hero.cta': 'Download Zownload',
    'hero.code': 'View the code',
    'hero.platformsLabel': 'Supported platforms',
    'platforms.soon': 'Coming soon',
    'demo.title': 'Download',
    'demo.urlLabel': 'Enter URL',
    'demo.formatLabel': 'Format',
    'demo.mp3': 'MP3 (Audio)',
    'demo.mp4': 'MP4 (Video)',
    'demo.convert': 'Convert',
    'demo.analyzing': 'Analyzing',
    'demo.errorEmpty': 'Enter a URL.',
    'demo.ready': 'Analysis complete.',
    'demo.reset': 'View restored.',
    'demo.caption': 'Interactive demo of the real interface.',
    'demo.author': 'Author',
    'demo.duration': 'Duration',
    'demo.site': 'Site',
    'demo.quality': 'Quality',
    'demo.max': 'Requested maximum',
    'demo.resolution': 'Video resolution',
    'demo.download': 'Download',
    'demo.back': 'Back',
    'demo.youtubeTitle': 'YouTube video',
    'demo.playlistTitle': 'Playlist detected',
    'demo.genericTitle': 'Media detected',
    'demo.unknownAuthor': 'Original creator',
    'demo.playlistDuration': 'Multiple items',
    'demo.defaultSite': 'Supported site',
    'features.eyebrow': "What's included",
    'features.title': 'Built for friction-free downloading',
    'features.f1.t': 'Whole playlists',
    'features.f1.d': 'One URL downloads the entire list, one after another.',
    'features.f2.t': 'A queue with full control',
    'features.f2.d': 'Pause, resume or cancel. Progress for every item.',
    'features.f3.t': 'History with redownload',
    'features.f3.d': 'Download anything again with one click.',
    'features.f4.t': 'Metadata and artwork',
    'features.f4.d': 'Title, author, thumbnail and album embedded in every file.',
    'features.f5.t': 'ZIP or file by file',
    'features.f5.d': 'Playlists packed as one .zip or downloaded individually.',
    'features.f6.t': 'Local engine, no servers',
    'features.f6.d': 'yt-dlp and ffmpeg live on your device. No accounts, no clouds.',
    'features.f7.t': 'English and Spanish',
    'features.f7.d': 'The whole interface in your language.',
    'features.f8.t': 'Synced lyrics',
    'features.f8.d': 'Automatically downloads and embeds synced lyrics inside every MP3 from Spotify, YouTube, YouTube Music, and SoundCloud.',
    'steps.eyebrow': 'How it works',
    'steps.title': 'Three steps',
    'steps.s1.t': 'Paste the URL',
    'steps.s1.d': 'A video or playlist URL from any supported site.',
    'steps.s2.t': 'Pick the format',
    'steps.s2.d': 'MP3 or MP4, and the quality you want.',
    'steps.s3.t': 'Download',
    'steps.s3.d': 'Zownload handles the queue, metadata, lyrics, and the final file.',
    'steps.showcaseBadge': 'In action',
    'steps.showcaseAlt': 'Preview of Zownload downloading media step by step',
    'steps.showcaseCaption': 'Real usage flow: analyze a link, pick a format, and download in seconds.',
    'downloads.eyebrow': 'Downloads',
    'downloads.title': 'Get Zownload',
    'downloads.sub': 'Officially distributed via GitHub Releases (v1.2.0). Direct one-click downloads, with an optional visual install guide for each package.',
    'downloads.os': 'Your system',
    'downloads.guide': 'Install guide',
    'downloads.win.name': 'Windows',
    'downloads.win.note': 'x64 · v1.2.0',
    'downloads.linux.name': 'Linux',
    'downloads.linux.note': 'x64 · v1.2.0',
    'downloads.linux.portable': 'Portable',
    'downloads.android.name': 'Android',
    'downloads.android.note': 'arm64-v8a · v1.2.0',
    'downloads.android.desc': 'Direct APK download for ARM64 Android devices.',
    'downloads.mac.name': 'macOS',
    'downloads.mac.note': 'Apple Silicon · Intel',
    'downloads.mac.badge': 'Contributors welcome',
    'downloads.mac.desc': 'On a Mac? We welcome collaborators to help build, test, and validate the macOS release. Jump in on GitHub!',
    'downloads.mac.btn': 'Contribute on GitHub',
    'downloads.cli.name': 'CLI (Terminal)',
    'downloads.cli.note': 'Windows · Linux · macOS · v1.2.0',
    'downloads.cli.badge': 'Available',
    'downloads.cli.desc': 'The same local engine in your terminal with arrow-key menus and a progress bar.',
    'downloads.cli.usageBtn': 'How to use the CLI',
    'downloads.cli.binBtn': 'Binaries',
    'cli.title': 'How to use Zownload CLI',
    'cli.sub': 'Navigate options with arrow keys and press Enter. For playlists, choose between a folder or a .zip archive.',
    'cli.firstRun': 'First run: the first time you run zownload, it automatically downloads the required local engine components (yt-dlp and ffmpeg) once. Subsequent runs start immediately.',
    'cli.c1.t': 'Full interactive mode',
    'cli.c1.d': 'Prompts for a URL, analyzes the link, and lets you pick format and quality with arrow keys.',
    'cli.c2.t': 'Analyze a URL directly',
    'cli.c2.d': 'Analyzes immediately and prompts for format, quality, and .zip output on playlists.',
    'cli.c3.t': 'Preselect audio or video',
    'cli.c3.d': 'Pass audio or video as the second argument to prompt only for quality.',
    'cli.c4.t': 'Output folder & engine',
    'cli.c4.d': 'Defaults to your current folder. Use zownload engine status|install|update to manage local binaries.',
    'winSecurity.title': 'Windows 11 note: Smart App Control',
    'winSecurity.reason': 'Zownload does not have a digital code-signing certificate yet, so Windows 11 Smart App Control may block the installer or zownload.exe (CLI).',
    'winSecurity.steps': 'To allow it, turn it off in: Windows Security → App & browser control → Smart App Control settings → Off.',
    'copy.btn': 'Copy',
    'copy.done': 'Copied',
    'trust.text': 'Your device does the work. Nothing leaves it.',
    'trust.sub': 'The yt-dlp + ffmpeg engine runs locally. No servers, no accounts, no tracking.',
    'trust.link': 'Read the code',
    'footer.made': 'Built with Tauri, React, TypeScript and Rust',
    'footer.releases': 'GitHub Releases',
    'guide.close': 'Close guide',
  },
}

const INSTALL_GUIDES = {
  exe: {
    gif: 'exe.gif',
    url: 'https://github.com/zahidzta/zownload_application/releases/download/app-v1.2.0/Zownload_1.2.0_x64-setup.exe',
    es: {
      platform: 'Windows · Instalador .exe (NSIS)',
      title: 'Cómo instalar Zownload (.exe)',
      hint: 'Ejecuta el instalador descargado y sigue el asistente. Si Windows SmartScreen aparece, selecciona «Más información» → «Ejecutar de todas formas». En Windows 11, si Control inteligente de aplicaciones lo bloquea (Zownload aún no tiene certificado de firma de código), desactívalo en Seguridad de Windows → Control de aplicaciones y navegador → Configuración de Control inteligente de aplicaciones → Desactivado.',
      dlLabel: 'Descargar .exe',
      alt: 'Guía animada para instalar Zownload en Windows usando el instalador .exe',
    },
    en: {
      platform: 'Windows · .exe Installer (NSIS)',
      title: 'How to install Zownload (.exe)',
      hint: 'Run the downloaded installer and follow the setup wizard. If Windows SmartScreen appears, choose "More info" → "Run anyway". On Windows 11, if Smart App Control blocks it (Zownload does not have a code-signing certificate yet), disable it in Windows Security → App & browser control → Smart App Control settings → Off.',
      dlLabel: 'Download .exe',
      alt: 'Animated guide showing how to install Zownload on Windows with the .exe installer',
    },
  },
  msi: {
    gif: 'msi.gif',
    url: 'https://github.com/zahidzta/zownload_application/releases/download/app-v1.2.0/Zownload_1.2.0_x64_en-US.msi',
    es: {
      platform: 'Windows · Paquete .msi (WiX)',
      title: 'Cómo instalar Zownload (.msi)',
      hint: 'Abre el archivo .msi con doble clic y completa el asistente de Windows Installer. En Windows 11, si Control inteligente de aplicaciones lo bloquea (Zownload aún no tiene certificado de firma de código), desactívalo en Seguridad de Windows → Control de aplicaciones y navegador → Configuración de Control inteligente de aplicaciones → Desactivado.',
      dlLabel: 'Descargar .msi',
      alt: 'Guía animada para instalar Zownload en Windows usando el paquete .msi',
    },
    en: {
      platform: 'Windows · .msi Package (WiX)',
      title: 'How to install Zownload (.msi)',
      hint: 'Double-click the .msi package and follow the Windows Installer wizard. On Windows 11, if Smart App Control blocks it (Zownload does not have a code-signing certificate yet), disable it in Windows Security → App & browser control → Smart App Control settings → Off.',
      dlLabel: 'Download .msi',
      alt: 'Animated guide showing how to install Zownload on Windows with the .msi package',
    },
  },
  appimage: {
    gif: 'appimage.gif',
    url: 'https://github.com/zahidzta/zownload_application/releases/download/app-v1.2.0/Zownload_1.2.0_amd64.AppImage',
    es: {
      platform: 'Linux · .AppImage (x64)',
      title: 'Cómo ejecutar Zownload (.AppImage)',
      hint: 'Otorga permiso de ejecución (chmod +x o desde Propiedades → Permisos) y ábrelo directamente sin instalar paquetes extra.',
      dlLabel: 'Descargar .AppImage',
      alt: 'Guía animada para ejecutar Zownload en Linux usando .AppImage',
    },
    en: {
      platform: 'Linux · .AppImage (x64)',
      title: 'How to run Zownload (.AppImage)',
      hint: 'Mark the file as executable (chmod +x or via Properties → Permissions) and launch it directly with no extra installation.',
      dlLabel: 'Download .AppImage',
      alt: 'Animated guide showing how to run Zownload on Linux with the .AppImage package',
    },
  },
  deb: {
    gif: 'deb.gif',
    url: 'https://github.com/zahidzta/zownload_application/releases/download/app-v1.2.0/Zownload_1.2.0_amd64.deb',
    es: {
      platform: 'Linux · Paquete .deb (Debian / Ubuntu)',
      title: 'Cómo instalar Zownload (.deb)',
      hint: 'Ábrelo con tu centro de software o instálalo desde la terminal con: sudo apt install ./Zownload_1.2.0_amd64.deb',
      dlLabel: 'Descargar .deb',
      alt: 'Guía animada para instalar Zownload en Linux usando el paquete .deb',
    },
    en: {
      platform: 'Linux · .deb Package (Debian / Ubuntu)',
      title: 'How to install Zownload (.deb)',
      hint: 'Open it with your software center or install from the terminal with: sudo apt install ./Zownload_1.2.0_amd64.deb',
      dlLabel: 'Download .deb',
      alt: 'Animated guide showing how to install Zownload on Linux with the .deb package',
    },
  },
  apk: {
    gif: 'apk.gif',
    url: 'https://github.com/zahidzta/zownload_application/releases/download/app-v1.2.0/Zownload_1.2.0_arm64-v8a.apk',
    es: {
      platform: 'Android · Paquete .apk (arm64-v8a)',
      title: 'Cómo instalar Zownload (.apk)',
      hint: 'Abre el archivo .apk descargado en tu teléfono y permite la instalación desde esta fuente cuando Android lo solicite.',
      dlLabel: 'Descargar .apk',
      alt: 'Guía animada para instalar Zownload en Android usando el paquete .apk',
    },
    en: {
      platform: 'Android · .apk Package (arm64-v8a)',
      title: 'How to install Zownload (.apk)',
      hint: 'Open the downloaded .apk on your phone and allow installing from this source when Android prompts you.',
      dlLabel: 'Download .apk',
      alt: 'Animated guide showing how to install Zownload on Android with the .apk package',
    },
  },
}

const STORAGE_KEY = 'zownload-landing-locale'

function t(locale, key) {
  return I18N[locale][key] ?? I18N.en[key] ?? key
}

function detectLocale() {
  try {
    const stored = window.localStorage.getItem(STORAGE_KEY)
    if (stored === 'es' || stored === 'en') return stored
  } catch {
    /* almacenamiento no disponible */
  }
  return navigator.language?.toLowerCase().startsWith('es') ? 'es' : 'en'
}

let locale = detectLocale()
let activeGuideKey = null
let lastPreviewUrl = DEMO_DEFAULT_URL

function applyLocale() {
  document.documentElement.lang = locale
  document.title = t(locale, 'title')
  const meta = document.querySelector('meta[name="description"]')
  if (meta) meta.setAttribute('content', t(locale, 'meta.desc'))

  document.querySelectorAll('[data-i18n]').forEach((el) => {
    el.textContent = t(locale, el.dataset.i18n)
  })
  document.querySelectorAll('[data-i18n-html]').forEach((el) => {
    el.innerHTML = t(locale, el.dataset.i18nHtml)
  })
  document.querySelectorAll('[data-i18n-aria]').forEach((el) => {
    el.setAttribute('aria-label', t(locale, el.dataset.i18nAria))
  })
  document.querySelectorAll('[data-i18n-alt]').forEach((el) => {
    el.setAttribute('alt', t(locale, el.dataset.i18nAlt))
  })

  const code = document.getElementById('lang-code')
  if (code) code.textContent = locale.toUpperCase()
  rebuildQualitySelect()
  if (demoState === 'preview') renderDemoPreview(lastPreviewUrl)
  if (activeGuideKey) renderGuideCopy(activeGuideKey)
}

function rebuildQualitySelect() {
  const select = document.getElementById('demo-quality')
  if (!select) return
  const format = document.querySelector('input[name="demo-format"]:checked')?.value ?? 'mp3'
  const isMp3 = format === 'mp3'
  const values = isMp3 ? ['320 kbps', '256 kbps', '192 kbps', '128 kbps'] : ['2160p', '1440p', '1080p', '720p', '480p']
  select.innerHTML = values.map((v) => `<option>${v}</option>`).join('')
  const hint = document.getElementById('demo-quality-hint')
  if (hint) hint.textContent = t(locale, isMp3 ? 'demo.max' : 'demo.resolution')
}

/* ---------- Selector de idioma ---------- */

const toggle = document.getElementById('lang-toggle')
if (toggle) {
  toggle.addEventListener('click', () => {
    locale = locale === 'es' ? 'en' : 'es'
    try {
      window.localStorage.setItem(STORAGE_KEY, locale)
    } catch {
      /* almacenamiento no disponible */
    }
    applyLocale()
  })
}

/* ---------- Detección de sistema operativo ---------- */

function detectOS() {
  const ua = navigator.userAgent
  if (/Android/i.test(ua)) return 'android'
  const platform = navigator.userAgentData?.platform ?? navigator.platform ?? ''
  if (/win/i.test(platform)) return 'win'
  if (/mac/i.test(platform)) return 'mac'
  if (/linux/i.test(platform)) return 'linux'
  return null
}

function markOS() {
  const os = detectOS()
  if (!os) return
  const panel = document.getElementById(`platform-${os}`)
  if (!panel) return
  panel.classList.add('is-current-os')
  const badge = panel.querySelector('.platform-badge')
  if (badge) badge.hidden = false
}

/* ---------- Demo interactiva ---------- */

const demo = {
  input: document.getElementById('demo-input'),
  preview: document.getElementById('demo-preview'),
  convert: document.getElementById('demo-convert'),
  convertLabel: document.getElementById('demo-convert-label'),
  spinner: document.getElementById('demo-spinner'),
  url: document.getElementById('demo-url'),
  error: document.getElementById('demo-error'),
  radios: Array.from(document.querySelectorAll('input[name="demo-format"]')),
  status: document.getElementById('demo-status'),
  back: document.getElementById('demo-back'),
  thumbImg: document.getElementById('demo-thumb-img'),
  previewTitle: document.getElementById('demo-preview-title'),
  previewAuthor: document.getElementById('demo-preview-author'),
  previewDuration: document.getElementById('demo-preview-duration'),
  previewSite: document.getElementById('demo-preview-site'),
}

let demoState = 'input'
let demoTimer = null

function extractYouTubeId(rawUrl) {
  try {
    const parsed = new URL(rawUrl)
    const host = parsed.hostname.replace(/^www\./i, '').toLowerCase()
    if (host === 'youtu.be') {
      const seg = parsed.pathname.split('/').filter(Boolean)[0]
      if (seg && /^[a-zA-Z0-9_-]{11}$/.test(seg)) return seg
    }
    if (host === 'youtube.com' || host === 'm.youtube.com' || host === 'music.youtube.com') {
      const v = parsed.searchParams.get('v')
      if (v && /^[a-zA-Z0-9_-]{11}$/.test(v)) return v
      const parts = parsed.pathname.split('/').filter(Boolean)
      if ((parts[0] === 'shorts' || parts[0] === 'embed' || parts[0] === 'live') && parts[1] && /^[a-zA-Z0-9_-]{11}$/.test(parts[1])) {
        return parts[1]
      }
    }
  } catch {
    /* URL no estándar */
  }
  return null
}

function detectSiteLabel(rawUrl) {
  try {
    const host = new URL(rawUrl).hostname.replace(/^www\./i, '').toLowerCase()
    if (host === 'youtu.be' || host.endsWith('youtube.com')) return 'YouTube'
    if (host === 'spotify.link' || host === 'spoti.fi' || host.endsWith('spotify.com')) return 'Spotify'
    if (host.includes('soundcloud.com')) return 'SoundCloud'
    if (host.includes('vimeo.com')) return 'Vimeo'
    if (host.includes('twitch.tv')) return 'Twitch'
    if (host.includes('tiktok.com')) return 'TikTok'
    if (host.includes('instagram.com')) return 'Instagram'
    if (host === 'x.com' || host.includes('twitter.com')) return 'X'
    if (host.includes('bandcamp.com')) return 'Bandcamp'
    return host
  } catch {
    return t(locale, 'demo.defaultSite')
  }
}

function resolveDemoMeta(rawUrl) {
  const videoId = extractYouTubeId(rawUrl)
  const site = detectSiteLabel(rawUrl)

  if (videoId === DEMO_DEFAULT_VIDEO_ID) {
    return {
      title: 'Caldo de ratas',
      author: 'David Esparza El R12',
      duration: '2:48',
      site: 'YouTube',
      thumb: `https://i.ytimg.com/vi/${DEMO_DEFAULT_VIDEO_ID}/hqdefault.jpg`,
    }
  }

  let isPlaylist = false
  try {
    const parsed = new URL(rawUrl)
    isPlaylist = parsed.searchParams.has('list') || /playlist/i.test(parsed.pathname)
  } catch {
    /* ignorar */
  }

  if (videoId) {
    return {
      title: isPlaylist ? t(locale, 'demo.playlistTitle') : t(locale, 'demo.youtubeTitle'),
      author: t(locale, 'demo.unknownAuthor'),
      duration: isPlaylist ? t(locale, 'demo.playlistDuration') : '3:42',
      site: 'YouTube',
      thumb: `https://i.ytimg.com/vi/${videoId}/hqdefault.jpg`,
    }
  }

  return {
    title: isPlaylist ? t(locale, 'demo.playlistTitle') : t(locale, 'demo.genericTitle'),
    author: t(locale, 'demo.unknownAuthor'),
    duration: isPlaylist ? t(locale, 'demo.playlistDuration') : '4:15',
    site,
    thumb: null,
  }
}

function renderDemoPreview(rawUrl) {
  const meta = resolveDemoMeta(rawUrl)
  if (demo.previewTitle) demo.previewTitle.textContent = meta.title
  if (demo.previewAuthor) demo.previewAuthor.textContent = meta.author
  if (demo.previewDuration) demo.previewDuration.textContent = meta.duration
  if (demo.previewSite) demo.previewSite.textContent = meta.site

  if (demo.thumbImg) {
    if (meta.thumb) {
      if (demo.thumbImg.dataset.loadedSrc === meta.thumb && demo.thumbImg.complete && demo.thumbImg.naturalWidth > 0) {
        demo.thumbImg.hidden = false
      } else {
        demo.thumbImg.hidden = true
        demo.thumbImg.onload = () => {
          demo.thumbImg.dataset.loadedSrc = meta.thumb
          demo.thumbImg.hidden = false
        }
        demo.thumbImg.onerror = () => {
          demo.thumbImg.hidden = true
        }
        demo.thumbImg.alt = meta.title
        demo.thumbImg.src = meta.thumb
      }
    } else {
      demo.thumbImg.hidden = true
      demo.thumbImg.removeAttribute('src')
      delete demo.thumbImg.dataset.loadedSrc
    }
  }
}

function setDemoState(next) {
  demoState = next
  const analyzing = next === 'analyzing'
  demo.input.hidden = next === 'preview'
  demo.preview.hidden = next !== 'preview'
  demo.url.disabled = analyzing
  demo.convert.disabled = analyzing
  demo.radios.forEach((radio) => {
    radio.disabled = analyzing
  })
  demo.convertLabel.textContent = t(locale, analyzing ? 'demo.analyzing' : 'demo.convert')
  demo.spinner.hidden = !analyzing
}

function announce(message) {
  demo.status.textContent = ''
  window.setTimeout(() => {
    demo.status.textContent = message
  }, 30)
}

function runDemoConvert() {
  const value = demo.url.value.trim()
  if (!value) {
    demo.error.hidden = false
    demo.url.focus()
    return
  }
  demo.error.hidden = true
  lastPreviewUrl = value
  setDemoState('analyzing')
  demoTimer = window.setTimeout(() => {
    renderDemoPreview(lastPreviewUrl)
    rebuildQualitySelect()
    setDemoState('preview')
    announce(t(locale, 'demo.ready'))
    demo.back.focus()
  }, 500)
}

if (demo.convert) {
  demo.convert.addEventListener('click', runDemoConvert)

  demo.url.addEventListener('keydown', (event) => {
    if (event.key === 'Enter') {
      event.preventDefault()
      runDemoConvert()
    }
  })

  demo.url.addEventListener('input', () => {
    if (!demo.error.hidden) demo.error.hidden = true
  })

  demo.back.addEventListener('click', () => {
    window.clearTimeout(demoTimer)
    setDemoState('input')
    announce(t(locale, 'demo.reset'))
    demo.url.focus()
  })

  demo.radios.forEach((radio) => {
    radio.addEventListener('change', () => {
      if (demoState !== 'preview') rebuildQualitySelect()
    })
  })
}

/* ---------- Modal de tutoriales de instalación (bajo demanda) ---------- */

const guideModal = {
  root: document.getElementById('guide-modal'),
  dialog: document.querySelector('#guide-modal .guide-dialog'),
  closeBtn: document.getElementById('guide-close'),
  platform: document.getElementById('guide-modal-platform'),
  title: document.getElementById('guide-modal-title'),
  hint: document.getElementById('guide-modal-hint'),
  img: document.getElementById('guide-img'),
  loading: document.getElementById('guide-loading'),
  dl: document.getElementById('guide-modal-dl'),
  dlLabel: document.getElementById('guide-modal-dl-label'),
}

let lastGuideTrigger = null

function renderGuideCopy(key) {
  const entry = INSTALL_GUIDES[key]
  if (!entry) return
  const copy = entry[locale] ?? entry.en
  guideModal.platform.textContent = copy.platform
  guideModal.title.textContent = copy.title
  guideModal.hint.textContent = copy.hint
  guideModal.dl.href = entry.url
  guideModal.dlLabel.textContent = copy.dlLabel
  guideModal.img.alt = copy.alt
}

function openGuide(key, triggerEl) {
  const entry = INSTALL_GUIDES[key]
  if (!entry || !guideModal.root) return

  activeGuideKey = key
  lastGuideTrigger = triggerEl ?? document.activeElement
  renderGuideCopy(key)

  guideModal.loading.hidden = false
  guideModal.img.onload = () => {
    guideModal.loading.hidden = true
  }
  guideModal.img.onerror = () => {
    guideModal.loading.hidden = true
  }
  guideModal.img.src = entry.gif

  guideModal.root.hidden = false
  document.body.classList.add('modal-open')
  guideModal.closeBtn.focus()
}

function closeGuide() {
  if (!guideModal.root || guideModal.root.hidden) return

  guideModal.root.hidden = true
  document.body.classList.remove('modal-open')
  guideModal.loading.hidden = true
  guideModal.img.onload = null
  guideModal.img.onerror = null
  guideModal.img.removeAttribute('src')
  guideModal.img.alt = ''
  activeGuideKey = null

  if (lastGuideTrigger && typeof lastGuideTrigger.focus === 'function') {
    lastGuideTrigger.focus()
  }
  lastGuideTrigger = null
}

document.querySelectorAll('[data-guide]').forEach((btn) => {
  btn.addEventListener('click', () => {
    openGuide(btn.dataset.guide, btn)
  })
})

if (guideModal.root) {
  guideModal.root.querySelectorAll('[data-guide-close]').forEach((el) => {
    el.addEventListener('click', closeGuide)
  })

  document.addEventListener('keydown', (event) => {
    if (guideModal.root.hidden) return
    if (event.key === 'Escape') {
      event.preventDefault()
      closeGuide()
      return
    }
    if (event.key === 'Tab') {
      const focusables = [guideModal.closeBtn, guideModal.dl].filter(Boolean)
      if (focusables.length < 2) return
      const first = focusables[0]
      const last = focusables[focusables.length - 1]
      if (event.shiftKey && document.activeElement === first) {
        event.preventDefault()
        last.focus()
      } else if (!event.shiftKey && document.activeElement === last) {
        event.preventDefault()
        first.focus()
      }
    }
  })
}

/* ---------- Aparición al hacer scroll ---------- */

if (window.matchMedia('(prefers-reduced-motion: no-preference)').matches) {
  const revealTargets = document.querySelectorAll('.reveal')
  if ('IntersectionObserver' in window) {
    const observer = new IntersectionObserver(
      (entries) => {
        entries.forEach((entry) => {
          if (entry.isIntersecting) {
            entry.target.classList.add('in')
            observer.unobserve(entry.target)
          }
        })
      },
      { threshold: 0.12 }
    )
    revealTargets.forEach((el) => observer.observe(el))
  } else {
    revealTargets.forEach((el) => el.classList.add('in'))
  }
} else {
  document.querySelectorAll('.reveal').forEach((el) => el.classList.add('in'))
}

/* ---------- Copiar comandos CLI ---------- */

document.querySelectorAll('[data-copy]').forEach((btn) => {
  btn.addEventListener('click', async () => {
    const value = btn.dataset.copy
    if (!value) return
    try {
      await navigator.clipboard.writeText(value)
      btn.textContent = t(locale, 'copy.done')
      window.setTimeout(() => {
        btn.textContent = t(locale, 'copy.btn')
      }, 1800)
    } catch {
      /* portapapeles no disponible */
    }
  })
})

/* ---------- Inicio ---------- */

document.documentElement.classList.add('js')
applyLocale()
markOS()
