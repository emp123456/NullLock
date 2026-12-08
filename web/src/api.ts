import type { DirSnapshot, AliasMap, PendingItem } from './types'

export interface ApiResult<T = unknown> {
  ok: boolean
  message: string
  data?: T
}

async function post<T>(op: string, body: unknown): Promise<ApiResult<T>> {
  try {
    const res = await fetch(`/api/${op}`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(body),
    })
    return (await res.json()) as ApiResult<T>
  } catch (e) {
    return { ok: false, message: `sem conexão com o backend: ${e}` }
  }
}

export interface LockItem {
  path: string
  is_dir: boolean
}

export interface LockOpts {
  items: LockItem[]
  keep: boolean
  no_compress: boolean
  cipher: 'aes' | 'chacha'
  pw: string
}

export interface StateData {
  name: string
  version: string
  cwd: string
  memory_locked: boolean
  panic_configured: boolean
  dir: DirSnapshot
}

export interface AutoRelockSettings {
  auto_relock_minutes: number
}

export const api = {
  state: (): Promise<ApiResult<StateData>> => fetch('/api/state').then((r) => r.json()),

  queue: (): Promise<ApiResult<{ items: PendingItem[] }>> =>
    fetch('/api/queue').then((r) => r.json()),
  queueSave: (items: PendingItem[]) => post('queue', { items }),
  resolve: (paths: string[]) => post<{ items: PendingItem[] }>('resolve', { paths }),

  settings: (): Promise<ApiResult<AutoRelockSettings>> =>
    fetch('/api/settings').then((r) => r.json()),
  saveSettings: (auto_relock_minutes: number) =>
    post('settings', { auto_relock_minutes }),

  nav: (dir: string) => post<DirSnapshot>('nav', { dir }),
  navUp: (dir: string) => post<DirSnapshot>('nav_up', { dir }),
  aliases: () => post<{ aliases: AliasMap }>('aliases', {}),
  setAlias: (path: string, alias: string) =>
    post('alias', { path, alias }),

  lock: (o: LockOpts) => post('lock', o),
  unlock: (path: string, dest: string, force: boolean, pw: string) =>
    post<{ out_path: string }>('unlock', { path, dest, force, pw }),
  relock: (path: string) => post('relock', { path }),
  lockOpen: () => post<{ done: number; total: number }>('lock_open', {}),
  remove: (path: string, force: boolean, pw: string) =>
    post('delete', { path, force, pw }),
  run: (path: string, args: string, pw: string) =>
    post<{ exit_code: number }>('run', { path, args, pw }),
  copy: (path: string, pw: string) => post('copy', { path, pw }),
  info: (path: string) => post<{ rows: { label: string; value: string }[] }>('info', { path }),

  panicStatus: () => post<{ configured: boolean }>('panic_status', {}),
  panicSet: (pw: string, pw2: string) => post('panic_set', { pw, pw2 }),
  wipe: (dir: string, recursive: boolean, del: boolean, pw: string) =>
    post('wipe', { dir, recursive, delete: del, pw }),
  cancel: () => post('cancel', {}),
  open: (path: string) => post('open', { path }),
}
