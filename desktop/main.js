// NullLock — janela nativa (Electron) sobre o servidor local do binário Rust.
//
// A criptografia (Argon2id + AES, ghost, wipe) roda inteira no processo Rust
// (`nullock gui`). A janela apenas:
//   1. lança o binário com NULLOCK_SHELL=1;
//   2. lê a URL da porta local do stdout;
//   3. abre uma janela frameless preto + roxo carregando a UI Tailwind/React.
//
// Sem rede externa, sem tokens, sem API própria: só loopback + arquivos
// embutidos no binário.

const { app, BrowserWindow, ipcMain, shell, nativeImage } = require('electron')
const { spawn } = require('child_process')
const { existsSync } = require('node:fs')
const { join } = require('node:path')
const http = require('node:http')

const DEBUG = process.env.NULLOCK_DEBUG === '1'

const ROOT = join(__dirname, '..')

// Ícone da janela (identidade Null*: escudo preto + roxo).
const iconPath = join(__dirname, 'assets', 'nullock.png')
const ICON = existsSync(iconPath) ? nativeImage.createFromPath(iconPath) : null

let mainWindow = null
let backend = null
let backendUrl = null
let quitting = false
let forceClose = false
let urlFound = false
let bootError = null

const gotLock = app.requestSingleInstanceLock()
if (!gotLock) {
  app.quit()
} else {
  app.on('second-instance', () => {
    if (mainWindow) {
      if (mainWindow.isMinimized()) mainWindow.restore()
      mainWindow.show()
      mainWindow.focus()
    }
  })
}

app.setName('NullLock')

// ---------------------------------------------------------------------------
// Backend Rust
// ---------------------------------------------------------------------------

function resolveBinary() {
  if (process.env.NULLOCK_BIN) return process.env.NULLOCK_BIN
  const exe = process.platform === 'win32' ? 'nullock.exe' : 'nullock'
  const release = join(ROOT, 'target', 'release', exe)
  const debug = join(ROOT, 'target', 'debug', exe)
  return existsSync(release) ? release : debug
}

function startBackend() {
  const bin = resolveBinary()
  if (!existsSync(bin)) {
    bootError = `binário não encontrado: ${bin}\nCompile com: cargo build`
    createWindow(null)
    return
  }
  const cwd = process.env.NULLOCK_HOME || app.getPath('home')
  backend = spawn(bin, ['gui'], {
    env: { ...process.env, NULLOCK_SHELL: '1' },
    cwd,
    stdio: ['ignore', 'pipe', 'pipe'],
  })
  backend.stdout.on('data', onChunk)
  backend.stderr.on('data', onChunk)
  backend.on('exit', (code, sig) => {
    if (!quitting) {
      bootError = bootError || `servidor encerrou (código ${code ?? sig})`
      if (mainWindow && !urlFound) renderBootError(mainWindow)
      else if (!mainWindow) app.quit()
      else app.quit()
    }
  })
  backend.on('error', (err) => {
    bootError = `falha ao iniciar o servidor: ${err.message}`
    if (mainWindow) renderBootError(mainWindow)
    else app.quit()
  })
}

function onChunk(data) {
  const text = data.toString()
  if (DEBUG) process.stderr.write(text)
  const m = text.match(/NULLOCK_URL=(\S+)/)
  if (m && !urlFound) {
    urlFound = true
    backendUrl = m[1]
    createWindow(m[1])
  }
}

// ---------------------------------------------------------------------------
// Janela
// ---------------------------------------------------------------------------

function createWindow(url) {
  mainWindow = new BrowserWindow({
    width: 1180,
    height: 800,
    minWidth: 920,
    minHeight: 640,
    frame: false,
    backgroundColor: '#060609',
    autoHideMenuBar: true,
    title: 'NullLock',
    icon: ICON || undefined,
    webPreferences: {
      contextIsolation: true,
      nodeIntegration: false,
      sandbox: true,
      // O watchdog de auto-trancamento roda no renderer; sem isto o Chromium
      // estrangula timers quando a janela é minimizada/fica em segundo plano
      // e o re-tranque por inatividade pode atrasar ou nunca acontecer.
      backgroundThrottling: false,
      preload: join(__dirname, 'preload.js'),
    },
  })

  // Ao fechar a janela (X, Alt+F4, fechar do sistema), re-tranca todos os
  // cofres abertos antes de encerrar — nunca deixa um cofre destrancado
  // largado no disco.
  mainWindow.on('close', (e) => {
    if (!forceClose) {
      e.preventDefault()
      gracefulClose()
    }
  })

  mainWindow.on('closed', () => {
    mainWindow = null
    quitNow()
  })

  if (ICON) mainWindow.setIcon(ICON)

  if (url) {
    mainWindow.loadURL(url)
  } else {
    renderBootError(mainWindow)
  }

  mainWindow.webContents.on('did-finish-load', () => {
    if (DEBUG) console.log('[desktop] UI carregada')
  })
  mainWindow.webContents.on('did-fail-load', (_e, code, desc, _urlU, isMain) => {
    if (isMain) {
      bootError = `a UI não carregou: ${code} ${desc}`
      renderBootError(mainWindow)
    }
  })

  // Nada de conteúdo externo: qualquer navegação para fora abre no navegador.
  mainWindow.webContents.setWindowOpenHandler(({ url: u }) => {
    shell.openExternal(u)
    return { action: 'deny' }
  })
  mainWindow.webContents.on('will-navigate', (e, u) => {
    if (!/^http:\/\/127\.0\.0\.1:\d+/.test(u)) {
      e.preventDefault()
      shell.openExternal(u)
    }
  })
}

function renderBootError(win) {
  const html = `<!doctype html><html><body style="background:#060609;color:#f4f4f5;font-family:sans-serif;display:flex;align-items:center;justify-content:center;height:100vh">
  <pre style="white-space:pre-wrap;max-width:640px;line-height:1.6">${escapeHtml(bootError || 'falha ao iniciar NullLock')}</pre></body></html>`
  void win.loadURL('data:text/html;charset=utf-8,' + encodeURIComponent(html))
}

function escapeHtml(s) {
  return s.replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c]))
}

// ---------------------------------------------------------------------------
// Controles de janela (preload)
// ---------------------------------------------------------------------------

ipcMain.on('win:min', () => mainWindow?.minimize())
ipcMain.on('win:max', () => {
  if (!mainWindow) return
  if (mainWindow.isMaximized()) mainWindow.unmaximize()
  else mainWindow.maximize()
})
ipcMain.on('win:close', () => mainWindow?.close())

// ---------------------------------------------------------------------------
// Encerramento com re-tranque
// ---------------------------------------------------------------------------

// Pede ao backend para re-trancar os cofres abertos (`POST /api/lock_open`).
// A janela só fecha depois que o pedido termina (ou esgota o tempo máximo);
// mesmo que estoure o tempo, o backend continua trancando e só então sai.
function postLockOpen() {
  return new Promise((resolve) => {
    if (!backendUrl) return resolve()
    let u
    try {
      u = new URL(backendUrl + '/api/lock_open')
    } catch {
      return resolve()
    }
    const req = http.request(
      {
        hostname: u.hostname,
        port: u.port,
        path: u.pathname,
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        timeout: 60000,
      },
      (res) => {
        res.resume()
        res.on('end', () => resolve())
        res.on('error', () => resolve())
      },
    )
    req.on('timeout', () => {
      req.destroy()
      resolve()
    })
    req.on('error', () => resolve())
    req.end('{}')
  })
}

function gracefulClose() {
  if (forceClose) return
  forceClose = true
  // Rede de segurança: nunca deixa o fechamento travado, aconteça o que
  // acontecer (o backend continua trancando sozinho ao receber o SIGTERM).
  const timer = setTimeout(finishClose, 65000)
  postLockOpen()
    .catch(() => {})
    .finally(() => {
      clearTimeout(timer)
      finishClose()
    })
}

function finishClose() {
  if (mainWindow) {
    try {
      mainWindow.destroy()
    } catch {}
    mainWindow = null
  }
  quitNow()
}

function quitNow() {
  if (quitting) return
  quitting = true
  if (backend) {
    try {
      backend.kill('SIGTERM')
    } catch {}
  }
  app.quit()
}

app.on('before-quit', (e) => {
  if (mainWindow && !forceClose) {
    e.preventDefault()
    gracefulClose()
  } else if (!forceClose) {
    quitNow()
  }
  // forceClose já é true: há um gracefulClose em andamento — ele termina
  // (finishClose → quitNow → app.quit()) e o encerramento segue daí, sem
  // matar o backend no meio do re-tranque.
})
app.on('window-all-closed', () => {
  quitNow()
})
app.on('activate', () => {
  if (mainWindow === null && urlFound) createWindow(null)
})

app.whenReady().then(() => {
  startBackend()
})