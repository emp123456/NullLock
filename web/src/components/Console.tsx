import { useEffect, useMemo, useRef } from 'react'
import { useApp } from '../state'
import type { LogKind } from '../types'
import {
  IconChevronDown,
  IconTerminal,
  IconTrash,
  IconX,
} from './Icons'

const KIND_STYLE: Record<LogKind, string> = {
  info: 'text-dim',
  ok: 'text-good',
  warn: 'text-amber',
  err: 'text-danger',
  ghost: 'text-accent',
}

function kindIcon(kind: LogKind) {
  switch (kind) {
    case 'ok':
      return '✓'
    case 'warn':
      return '⚠'
    case 'err':
      return '✖'
    case 'ghost':
      return '👻'
    default:
      return '◈'
  }
}

export default function Console() {
  const { logs, consoleOpen, setConsoleOpen, consoleH, clearLogs, busy } = useApp()
  const boxRef = useRef<HTMLDivElement>(null)

  useEffect(() => {
    if (consoleOpen && boxRef.current) {
      boxRef.current.scrollTop = boxRef.current.scrollHeight
    }
  }, [logs, consoleOpen, consoleH])

  const statusLine = useMemo(() => {
    if (busy) return 'trabalhando…'
    return 'pronto'
  }, [busy])

  if (!consoleOpen) {
    return (
      <button
        onClick={() => setConsoleOpen(true)}
        className="relative z-20 flex h-9 shrink-0 items-center gap-2 border-t border-accent/10 bg-ink2/70 px-4 text-[11.5px] text-faint backdrop-blur-xl transition hover:text-dim"
      >
        <IconTerminal className="h-4 w-4 text-accent" />
        Console · {logs.length} linha(s)
        <IconChevronDown className="ml-1 h-3.5 w-3.5 -rotate-90 text-faint" />
      </button>
    )
  }

  return (
    <div
      className="relative z-20 flex shrink-0 flex-col border-t border-accent/10 bg-ink2/75 backdrop-blur-xl"
      style={{ height: consoleH }}
    >
      <div className="flex h-9 shrink-0 items-center gap-2 px-4">
        <IconTerminal className="h-4 w-4 text-accent" />
        <span className="text-[11.5px] font-medium text-dim">Console</span>
        <span className="text-[10.5px] text-faint">·</span>
        <span className={`text-[10.5px] ${busy ? 'text-amber' : 'text-faint'}`}>{statusLine}</span>
        <div className="ml-auto flex items-center gap-1">
          <button
            onClick={clearLogs}
            title="Limpar console"
            className="rounded-md p-1.5 text-faint transition hover:bg-white/5 hover:text-mist"
          >
            <IconTrash className="h-3.5 w-3.5" />
          </button>
          <button
            onClick={() => setConsoleOpen(false)}
            title="Fechar console"
            className="rounded-md p-1.5 text-faint transition hover:bg-white/5 hover:text-mist"
          >
            <IconX className="h-3.5 w-3.5" />
          </button>
        </div>
      </div>
      <div
        ref={boxRef}
        className="min-h-0 flex-1 overflow-y-auto px-4 pb-3 font-mono text-[11.5px] leading-[1.65]"
      >
        {logs.length === 0 ? (
          <div className="pt-2 text-faint">— console vazio. Comece uma operação para ver o log ao vivo. —</div>
        ) : (
          logs.map((l) => (
            <div key={l.id} className={`whitespace-pre-wrap break-words ${KIND_STYLE[l.kind]}`}>
              <span className="mr-1.5 select-none text-faint">{kindIcon(l.kind)}</span>
              {l.text}
            </div>
          ))
        )}
      </div>
    </div>
  )
}