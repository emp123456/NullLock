import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useRef,
  useState,
  type ReactNode,
} from 'react'
import { api, type LockOpts } from './api'
import type {
  ActionKind,
  AliasMap,
  Entry,
  InfoRow,
  LogKind,
  LogLine,
  PendingItem,
  Toast,
  View,
} from './types'

interface ActionTarget {
  entry: Entry
  action: ActionKind
}

export type ModalState =
  | { type: 'action'; target: ActionTarget }
  | { type: 'rename'; target: Entry }
  | { type: 'info'; rows: InfoRow[] }
  | { type: 'panic-set' }
  | { type: 'wipe' }
  | { type: 'auto-relock' }
  | null

interface AppState {
  ready: boolean
  online: boolean
  version: string
  memoryLocked: boolean
  panicConfigured: boolean
  autoRelockMinutes: number

  cwd: string
  isRoot: boolean
  entries: Entry[]
  selected: Set<string>
  aliases: AliasMap

  view: View
  query: string

  pending: PendingItem[]
  busy: boolean
  batch: { done: number; total: number; label: string } | null

  logs: LogLine[]
  toasts: Toast[]
  modal: ModalState
  consoleOpen: boolean
  consoleH: number

  pushLog: (kind: LogKind, text: string) => void
  pushToast: (kind: LogKind, text: string) => void

  navigate: (dir: string) => void
  goUp: () => void
  refresh: () => void
  openDir: (path: string) => void
  setView: (v: View) => void
  setQuery: (q: string) => void
  toggleSelect: (entry: Entry) => void
  clearSelection: () => void
  setAlias: (path: string, alias: string) => void

  enqueue: (items: PendingItem[]) => void
  removePending: (index: number) => void
  clearPending: () => void

  runLock: (o: LockOpts) => Promise<void>
  runAction: (t: ActionTarget, pw: string, dest: string, force: boolean, args: string) => Promise<void>
  fetchInfo: (path: string) => Promise<void>
  runPanicSet: (pw: string, pw2: string) => Promise<void>
  runWipe: (dir: string, recursive: boolean, del: boolean, pw: string) => Promise<void>
  requestCancel: () => void

  openAction: (entry: Entry, action: ActionKind) => void
  openRename: (entry: Entry) => void
  openPanicSet: () => void
  openWipe: () => void
  openAutoRelock: () => void
  applyAutoRelock: (minutes: number) => Promise<void>
  quickRelock: (blockPath: string) => Promise<boolean>
  closeModal: () => void

  setConsoleOpen: (v: boolean) => void
  setConsoleH: (v: number) => void
  clearLogs: () => void
}

const Ctx = createContext<AppState | null>(null)

let idc = 1

export function AppProvider({ children }: { children: ReactNode }) {
  const [ready, setReady] = useState(false)
  const [online, setOnline] = useState(false)
  const [version, setVersion] = useState('')
  const [memoryLocked, setMemoryLocked] = useState(false)
  const [panicConfigured, setPanicConfigured] = useState(false)
  const [autoRelockMinutes, setAutoRelockMinutes] = useState(0)

  const [cwd, setCwd] = useState('')
  const [isRoot, setIsRoot] = useState(false)
  const [entries, setEntries] = useState<Entry[]>([])
  const [selected, setSelected] = useState<Set<string>>(new Set())
  const [aliases, setAliases] = useState<AliasMap>({})

  const [view, setView] = useState<View>('vaults')
  const [query, setQuery] = useState('')

  const [pending, setPending] = useState<PendingItem[]>([])
  const [busy, setBusy] = useState(false)
  const [batch, setBatch] = useState<{ done: number; total: number; label: string } | null>(null)

  const [logs, setLogs] = useState<LogLine[]>([])
  const [toasts, setToasts] = useState<Toast[]>([])
  const [modal, setModal] = useState<ModalState>(null)
  const [consoleOpen, setConsoleOpen] = useState(true)
  const [consoleH, setConsoleH] = useState(180)

  const cwdRef = useRef(cwd)
  cwdRef.current = cwd

  const pendingRef = useRef<PendingItem[]>([])
  pendingRef.current = pending

  // Auto-trancamento: última atividade do usuário. As senhas dos cofres
  // destrancados ficam retidas no processo Rust (sessão, só RAM) — o re-tranque
  // automático e o fechamento da janela usam o backend, nunca a UI.
  const lastActivityRef = useRef(Date.now())
  // Espelho leve (só caminhos dos blocos, sem senha) dos cofres abertos nesta
  // sessão — usado para o watchdog não varrer a pasta a cada segundo quando
  // não há nada aberto.
  const openBlocksRef = useRef<Set<string>>(new Set())

  const pushLog = useCallback((kind: LogKind, text: string) => {
    setLogs((prev) => {
      const next = [...prev, { id: idc++, kind, text }]
      return next.length > 600 ? next.slice(next.length - 600) : next
    })
  }, [])

  const pushToast = useCallback((kind: LogKind, text: string) => {
    const id = idc++
    setToasts((prev) => [...prev.slice(-3), { id, kind, text, born: Date.now() }])
    window.setTimeout(() => {
      setToasts((prev) => prev.filter((t) => t.id !== id))
    }, 3800)
  }, [])

  const persistQueue = useCallback(async (items: PendingItem[]) => {
    const r = await api.queueSave(items)
    if (!r.ok) pushLog('warn', r.message)
  }, [pushLog])

  const refresh = useCallback(async () => {
    const r = await api.nav(cwdRef.current)
    if (r.ok && r.data) {
      setCwd(r.data.cwd)
      setIsRoot(r.data.is_root)
      setEntries(r.data.entries)
    }
  }, [])

  const navigate = useCallback(
    async (dir: string) => {
      const r = await api.nav(dir)
      if (r.ok && r.data) {
        setCwd(r.data.cwd)
        setIsRoot(r.data.is_root)
        setEntries(r.data.entries)
        setSelected(new Set())
      } else if (r.message) {
        pushLog('warn', r.message)
      }
    },
    [pushLog],
  )

  const goUp = useCallback(async () => {
    const r = await api.navUp(cwdRef.current)
    if (r.ok && r.data) {
      setCwd(r.data.cwd)
      setIsRoot(r.data.is_root)
      setEntries(r.data.entries)
      setSelected(new Set())
    } else if (r.message) {
      pushLog('warn', r.message)
    }
  }, [pushLog])

  const openDir = useCallback((path: string) => {
    void api.open(path)
  }, [])

  const setAlias = useCallback(
    async (path: string, alias: string) => {
      const r = await api.setAlias(path, alias)
      if (r.ok) {
        setAliases((prev) => {
          const next = { ...prev }
          if (alias.trim()) next[path] = alias.trim()
          else delete next[path]
          return next
        })
        pushLog('ok', alias.trim() ? `nome amigável definido: ${alias.trim()}` : 'nome amigável removido')
      } else {
        pushLog('err', r.message)
      }
    },
    [pushLog],
  )

  const toggleSelect = useCallback((entry: Entry) => {
    setSelected((prev) => {
      const next = new Set(prev)
      if (next.has(entry.path)) next.delete(entry.path)
      else next.add(entry.path)
      return next
    })
  }, [])

  const clearSelection = useCallback(() => setSelected(new Set()), [])

  const enqueue = useCallback(
    (items: PendingItem[]) => {
      if (items.length === 0) return
      const seen = new Set(pendingRef.current.map((p) => p.path))
      const fresh = items.filter((i) => !seen.has(i.path) && !i.name.endsWith('.nullock'))
      if (fresh.length === 0) return
      const next = [...pendingRef.current, ...fresh]
      setPending(next)
      void persistQueue(next)
      pushLog('info', `📥 ${fresh.length} item(ns) na fila de trancamento`)
    },
    [persistQueue, pushLog],
  )

  const removePending = useCallback(
    (index: number) => {
      const next = pendingRef.current.filter((_, i) => i !== index)
      setPending(next)
      void persistQueue(next)
    },
    [persistQueue],
  )

  const clearPending = useCallback(() => {
    setPending([])
    void persistQueue([])
  }, [persistQueue])

  const runLock = useCallback(
    async (o: LockOpts) => {
      setBusy(true)
      setBatch({ done: 0, total: o.items.length, label: 'iniciando…' })
      const r = await api.lock(o)
      setBusy(false)
      setBatch(null)
      if (!r.ok) pushToast('err', r.message)
      else {
        pushToast('ok', r.message)
        setPending([])
        void persistQueue([])
        setSelected(new Set())
        // Os cofres foram criados na pasta de origem dos itens (que podem ter
        // sido arrastados de qualquer lugar do disco). Navega até lá e abre a
        // aba Cofres para o usuário ver os novos blocos na hora.
        const dirs = (r.data as { dirs?: string[] } | undefined)?.dirs ?? []
        if (dirs.length > 0) {
          setView('vaults')
          void navigate(dirs[0])
        } else {
          void refresh()
        }
      }
    },
    [pushToast, refresh, persistQueue, navigate],
  )

  const runAction = useCallback(
    async (t: ActionTarget, pw: string, dest: string, force: boolean, args: string) => {
      setBusy(true)
      let r
      if (t.action === 'unlock') r = await api.unlock(t.entry.path, dest, force, pw)
      else if (t.action === 'run') r = await api.run(t.entry.path, args, pw)
      else if (t.action === 'relock')
        r = await api.lock({
          items: [{ path: t.entry.path, is_dir: t.entry.is_dir }],
          keep: false,
          no_compress: false,
          cipher: 'aes',
          pw,
        })
      else if (t.action === 'delete') r = await api.remove(t.entry.path, force, pw)
      else r = await api.copy(t.entry.path, pw)
      setBusy(false)
      if (r.ok) {
        if (t.action === 'unlock') {
          // O backend retém a senha na sessão (só RAM) para o re-tranque
          // automático / fechamento da janela — a UI não guarda senha alguma.
          openBlocksRef.current.add(t.entry.path)
          lastActivityRef.current = Date.now()
        } else if (t.action === 'relock') {
          // Alvo do relock é o original restaurado; o bloco é original + .nullock.
          openBlocksRef.current.delete(`${t.entry.path}.nullock`)
        } else if (t.action === 'delete') {
          openBlocksRef.current.delete(t.entry.path)
        }
        pushToast('ok', r.message)
      } else {
        pushToast('err', r.message)
      }
      void refresh()
    },
    [pushToast, refresh],
  )

  const fetchInfo = useCallback(
    async (path: string) => {
      const r = await api.info(path)
      if (r.ok && r.data) setModal({ type: 'info', rows: r.data.rows })
      else pushToast('err', r.message)
    },
    [pushToast],
  )

  const runPanicSet = useCallback(
    async (pw: string, pw2: string) => {
      setBusy(true)
      const r = await api.panicSet(pw, pw2)
      setBusy(false)
      if (r.ok) {
        setPanicConfigured(true)
        setModal(null)
        pushToast('ok', r.message)
      } else {
        pushToast('err', r.message)
      }
    },
    [pushToast],
  )

  const runWipe = useCallback(
    async (dir: string, recursive: boolean, del: boolean, pw: string) => {
      setBusy(true)
      const r = await api.wipe(dir, recursive, del, pw)
      setBusy(false)
      if (r.ok) {
        setModal(null)
        pushToast('ok', r.message)
        void refresh()
      } else {
        pushToast('err', r.message)
      }
    },
    [pushToast, refresh],
  )

  const requestCancel = useCallback(() => {
    void api.cancel()
  }, [])

  const clearLogs = useCallback(() => setLogs([]), [])

  const applyAutoRelock = useCallback(
    async (minutes: number) => {
      const r = await api.saveSettings(minutes)
      if (r.ok) {
        setAutoRelockMinutes(minutes)
        lastActivityRef.current = Date.now()
        pushToast('ok', r.message)
        pushLog('ok', r.message)
      } else {
        pushToast('err', r.message)
      }
    },
    [pushToast, pushLog],
  )

  // Re-tranca um cofre aberto nesta sessão sem pedir a senha de novo (o
  // backend a retém em memória). Devolve `false` quando a senha não está
  // retida — aí a UI cai no fluxo com modal pedindo a senha.
  const quickRelock = useCallback(
    async (blockPath: string): Promise<boolean> => {
      const r = await api.relock(blockPath)
      if (r.ok) {
        openBlocksRef.current.delete(blockPath)
        pushToast('ok', r.message)
        void refresh()
        return true
      }
      return false
    },
    [pushToast, refresh],
  )

  // Boot: estado inicial
  useEffect(() => {
    let active = true
    ;(async () => {
      const s = await api.state()
      if (!active) return
      if (s.ok && s.data) {
        setVersion(s.data.version)
        setMemoryLocked(s.data.memory_locked)
        setPanicConfigured(s.data.panic_configured)
        const d = s.data.dir
        if (d) {
          setCwd(d.cwd)
          setIsRoot(d.is_root)
          setEntries(d.entries)
        }
      }
      const a = await api.aliases()
      if (active && a.ok && a.data) setAliases(a.data.aliases)
      const q = await api.queue()
      if (active && q.ok && q.data) {
        const valid = q.data.items.filter((i) => i.path && i.name)
        setPending(valid)
      }
      const st = await api.settings()
      if (active && st.ok && st.data) setAutoRelockMinutes(st.data.auto_relock_minutes)
      if (active) setReady(true)
    })()
    return () => {
      active = false
    }
  }, [])

  // SSE — console ao vivo
  useEffect(() => {
    const es = new EventSource('/api/events')
    es.onopen = () => setOnline(true)
    es.onerror = () => setOnline(false)
    es.onmessage = (e) => {
      try {
        const ev = JSON.parse(e.data) as {
          type: string
          kind?: string
          text?: string
          done?: number
          total?: number
          label?: string
          ok?: boolean
          message?: string
        }
        if (ev.type === 'log' && ev.text != null) {
          pushLog((ev.kind as LogKind) ?? 'info', ev.text)
        } else if (ev.type === 'progress') {
          setBatch({
            done: ev.done ?? 0,
            total: ev.total ?? 0,
            label: ev.label ?? '',
          })
        } else if (ev.type === 'done' && ev.message != null) {
          setBatch(null)
          pushToast(ev.ok ? 'ok' : 'err', ev.message)
        }
      } catch {
        /* linha inválida — ignora */
      }
    }
    return () => es.close()
  }, [pushLog, pushToast])

  // Atividade do usuário reseta o relógio do auto-trancamento. Atenção:
  // `mousemove` fica de fora de propósito — apenas passar o mouse sobre a
  // janela não é atividade; senão o relógio é zerado a cada movimento e o
  // tempo escolhido (ex.: 1 min) nunca chega a disparar.
  useEffect(() => {
    const onActivity = () => {
      lastActivityRef.current = Date.now()
    }
    const evts = ['keydown', 'mousedown', 'wheel', 'touchstart']
    for (const ev of evts) window.addEventListener(ev, onActivity)
    return () => {
      for (const ev of evts) window.removeEventListener(ev, onActivity)
    }
  }, [])

  // Watchdog: após o tempo de inatividade escolhido, pede ao backend para
  // re-trancar os cofres abertos da sessão (o backend guarda as senhas em
  // RAM e sabe o tipo real de cada cofre — arquivo ou pasta).
  useEffect(() => {
    if (autoRelockMinutes <= 0) return
    const iv = window.setInterval(async () => {
      // Nada aberto nesta sessão: nada a fazer (e nada de varrer a pasta a
      // cada segundo à toa).
      if (openBlocksRef.current.size === 0) return
      const elapsed = (Date.now() - lastActivityRef.current) / 1000
      if (elapsed < autoRelockMinutes * 60) return

      const r = await api.lockOpen()
      if (r.ok) {
        const done = r.data?.done ?? 0
        const total = r.data?.total ?? 0
        // O backend drena a sessão inteira — espelha o estado na UI.
        openBlocksRef.current = new Set()
        if (done > 0) {
          pushLog('ok', `🔒 auto-trancamento: ${done} cofre(s) re-trancado(s) após ${autoRelockMinutes} min de inatividade`)
          pushToast('ok', `🔒 ${done} cofre(s) re-trancado(s) por inatividade`)
          void refresh()
        } else if (total > 0) {
          pushLog('warn', `auto-trancamento: ${total - done} cofre(s) não puderam ser re-trancados`)
          void refresh()
        }
      }
    }, 1000)
    return () => window.clearInterval(iv)
  }, [autoRelockMinutes, pushLog, pushToast, refresh])

  const value = useMemo<AppState>(
    () => ({
      ready,
      online,
      version,
      memoryLocked,
      panicConfigured,
      autoRelockMinutes,
      cwd,
      isRoot,
      entries,
      selected,
      aliases,
      view,
      query,
      pending,
      busy,
      batch,
      logs,
      toasts,
      modal,
      consoleOpen,
      consoleH,
      pushLog,
      pushToast,
      navigate,
      goUp,
      refresh,
      openDir,
      setView,
      setQuery,
      toggleSelect,
      clearSelection,
      setAlias,
      enqueue,
      removePending,
      clearPending,
      runLock,
      runAction,
      fetchInfo,
      runPanicSet,
      runWipe,
      requestCancel,
      openAction: (entry, action) => setModal({ type: 'action', target: { entry, action } }),
      openRename: (entry) => setModal({ type: 'rename', target: entry }),
      openPanicSet: () => setModal({ type: 'panic-set' }),
      openWipe: () => setModal({ type: 'wipe' }),
      openAutoRelock: () => setModal({ type: 'auto-relock' }),
      applyAutoRelock,
      quickRelock,
      closeModal: () => setModal(null),
      setConsoleOpen,
      setConsoleH,
      clearLogs,
    }),
    [
      ready, online, version, memoryLocked, panicConfigured, autoRelockMinutes, cwd, isRoot, entries,
      selected, aliases, view, query, pending, busy, batch, logs, toasts, modal,
      consoleOpen, consoleH, pushLog, pushToast, navigate, goUp, refresh, openDir, toggleSelect,
      clearSelection, setAlias, enqueue, removePending, clearPending, runLock,
      runAction, fetchInfo, runPanicSet, runWipe, requestCancel, applyAutoRelock, quickRelock,
      clearLogs,
    ],
  )

  return <Ctx.Provider value={value}>{children}</Ctx.Provider>
}

export function useApp() {
  const ctx = useContext(Ctx)
  if (!ctx) throw new Error('useApp deve ser usado dentro de AppProvider')
  return ctx
}
