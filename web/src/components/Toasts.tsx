import { useApp } from '../state'
import type { LogKind } from '../types'

const KIND_ICON: Record<LogKind, string> = {
  info: '◈',
  ok: '✓',
  warn: '⚠',
  err: '✖',
  ghost: '👻',
}

const KIND_STYLE: Record<LogKind, string> = {
  info: 'text-accent border-accent/20 bg-accent/8',
  ok: 'text-good border-good/20 bg-good/8',
  warn: 'text-amber border-amber/20 bg-amber/8',
  err: 'text-danger border-danger/20 bg-danger/8',
  ghost: 'text-accent border-accent/20 bg-accent/8',
}

export default function Toasts() {
  const { toasts } = useApp()
  if (toasts.length === 0) return null
  return (
    <div className="pointer-events-none fixed bottom-5 right-5 z-[60] flex w-[340px] flex-col gap-2">
      {toasts.map((t) => (
        <div
          key={t.id}
          className={`animate-toast-in pointer-events-auto flex items-start gap-2.5 rounded-xl border px-3.5 py-3 shadow-card backdrop-blur-xl ${KIND_STYLE[t.kind]}`}
        >
          <span className="mt-px text-[13px] leading-none">{KIND_ICON[t.kind]}</span>
          <span className="min-w-0 flex-1 text-[12.5px] leading-snug">
            {t.text}
          </span>
        </div>
      ))}
    </div>
  )
}