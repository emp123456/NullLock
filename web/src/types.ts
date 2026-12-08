export interface Entry {
  name: string
  path: string
  is_dir: boolean
  is_vault: boolean
  size: number
  items: number
}

export interface DirSnapshot {
  cwd: string
  is_root: boolean
  entries: Entry[]
}

export type AliasMap = Record<string, string>

export interface PendingItem {
  path: string
  is_dir: boolean
  name: string
}

export type LogKind = 'info' | 'ok' | 'warn' | 'err' | 'ghost'

export interface LogLine {
  id: number
  kind: LogKind
  text: string
}

export interface Toast {
  id: number
  kind: LogKind
  text: string
  born: number
}

export type View = 'vaults' | 'files' | 'queue'

export type ActionKind = 'unlock' | 'run' | 'copy' | 'relock' | 'delete'

export interface AutoRelockSettings {
  auto_relock_minutes: number
}

export interface InfoRow {
  label: string
  value: string
}
