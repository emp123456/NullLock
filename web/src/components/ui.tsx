import type { ReactNode } from 'react'
import { useEffect } from 'react'
import { IconX } from './Icons'

export type Tone = 'primary' | 'ghost' | 'danger' | 'subtle'

const toneCls: Record<Tone, string> = {
  primary:
    'bg-gradient-to-br from-accent to-accent-deep text-white shadow-accent hover:brightness-110',
  ghost:
    'glass text-dim hover:text-mist hover:border-accent/30',
  danger:
    'bg-danger/15 text-danger border border-danger/30 hover:bg-danger/25',
  subtle: 'text-dim hover:text-mist hover:bg-white/5',
}

export function Button({
  tone = 'primary',
  className = '',
  children,
  ...props
}: React.ButtonHTMLAttributes<HTMLButtonElement> & { tone?: Tone }) {
  return (
    <button
      {...props}
      className={`inline-flex select-none items-center justify-center gap-1.5 rounded-[10px] px-3.5 py-2 text-[13px] font-medium transition active:scale-[0.97] disabled:cursor-not-allowed disabled:opacity-50 ${toneCls[tone]} ${className}`}
    >
      {children}
    </button>
  )
}

export function Chip({
  ok,
  warn,
  children,
}: {
  ok?: boolean
  warn?: boolean
  children: ReactNode
}) {
  const color = warn
    ? 'bg-amber/10 text-amber border-amber/25'
    : ok
      ? 'bg-good/10 text-good border-good/25'
      : 'bg-accent/10 text-accent border-accent/25'
  return (
    <span
      className={`inline-flex items-center gap-1.5 rounded-full border px-2.5 py-1 text-[11px] font-medium ${color}`}
    >
      <span
        className={`h-1.5 w-1.5 rounded-full ${warn ? 'bg-amber' : ok ? 'bg-good' : 'bg-accent'} ${ok === undefined ? 'animate-glow-pulse' : ''}`}
      />
      {children}
    </span>
  )
}

export function Field({
  label,
  hint,
  children,
}: {
  label: string
  hint?: string
  children: ReactNode
}) {
  return (
    <label className="block">
      <div className="mb-1.5 flex items-baseline justify-between">
        <span className="text-[12px] font-medium text-dim">{label}</span>
        {hint && <span className="text-[11px] text-faint">{hint}</span>}
      </div>
      {children}
    </label>
  )
}

export function TextInput(props: React.InputHTMLAttributes<HTMLInputElement>) {
  return (
    <input
      {...props}
      className={`w-full rounded-[10px] border border-accent/20 bg-ink3/70 px-3 py-2 text-[13px] text-mist outline-none placeholder:text-faint focus:border-accent/60 focus:ring-2 focus:ring-accent/20 ${props.className ?? ''}`}
    />
  )
}

export function PasswordInput(
  props: React.InputHTMLAttributes<HTMLInputElement>,
) {
  return <TextInput type="password" autoComplete="off" spellCheck={false} {...props} />
}

export function Toggle({
  checked,
  onChange,
  label,
  hint,
}: {
  checked: boolean
  onChange: (v: boolean) => void
  label: string
  hint?: string
}) {
  return (
    <button
      type="button"
      onClick={() => onChange(!checked)}
      className="flex w-full items-center justify-between gap-3 rounded-[10px] px-1 py-1 text-left"
    >
      <span>
        <span className="block text-[13px] text-mist">{label}</span>
        {hint && <span className="block text-[11px] text-faint">{hint}</span>}
      </span>
      <span
        className={`relative h-5 w-9 shrink-0 rounded-full transition ${checked ? 'bg-accent-strong' : 'bg-white/10'}`}
      >
        <span
          className={`absolute top-0.5 h-4 w-4 rounded-full bg-white transition-all ${checked ? 'left-[18px]' : 'left-0.5'}`}
        />
      </span>
    </button>
  )
}

export function Modal({
  title,
  sub,
  onClose,
  children,
  wide,
}: {
  title: string
  sub?: string
  onClose: () => void
  children: ReactNode
  wide?: boolean
}) {
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') onClose()
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [onClose])

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center p-6"
      onMouseDown={(e) => {
        if (e.target === e.currentTarget) onClose()
      }}
    >
      <div className="absolute inset-0 bg-[#030306]/80 backdrop-blur-sm" />
      <div
        className={`relative w-full ${wide ? 'max-w-lg' : 'max-w-md'} animate-pop-in rounded-[20px] border border-accent/20 bg-[linear-gradient(180deg,rgba(18,18,26,0.94),rgba(10,10,15,0.96))] p-6 shadow-accent`}
      >
        <div className="mb-5 flex items-start justify-between gap-4">
          <div>
            <h2 className="text-[15px] font-semibold tracking-tight text-mist">{title}</h2>
            {sub && <p className="mt-0.5 text-[12px] text-faint">{sub}</p>}
          </div>
          <button
            onClick={onClose}
            className="rounded-lg p-1.5 text-faint transition hover:bg-white/5 hover:text-mist"
            aria-label="fechar"
          >
            <IconX className="h-4 w-4" />
          </button>
        </div>
        <div className="space-y-4">{children}</div>
      </div>
    </div>
  )
}

export function ErrorBox({ text }: { text?: string | null }) {
  if (!text) return null
  return (
    <div className="rounded-[10px] border border-danger/30 bg-danger/10 px-3 py-2 text-[12px] text-danger">
      {text}
    </div>
  )
}

export function ProgressBar({
  done,
  total,
  label,
}: {
  done: number
  total: number
  label: string
}) {
  const pct = total > 0 ? Math.min(100, (done / total) * 100) : 0
  return (
    <div className="w-full">
      <div className="mb-1 flex items-center justify-between text-[11px] text-dim">
        <span className="truncate">{label}</span>
        <span className="ml-2 shrink-0 font-mono">
          {done}/{total}
        </span>
      </div>
      <div className="h-2 w-full overflow-hidden rounded-full bg-white/5">
        <div
          className={`h-full rounded-full bg-gradient-to-r from-accent to-accent-deep transition-all duration-300 ${done > 0 && done < total ? 'progress-stripes' : ''}`}
          style={{ width: `${pct}%` }}
        />
      </div>
    </div>
  )
}

export function EmptyState({
  icon,
  title,
  hint,
  children,
}: {
  icon: ReactNode
  title: string
  hint?: string
  children?: ReactNode
}) {
  return (
    <div className="flex flex-col items-center justify-center gap-3 py-16 text-center">
      <div className="flex h-14 w-14 items-center justify-center rounded-2xl border border-accent/20 bg-accent/5 text-accent">
        {icon}
      </div>
      <div>
        <div className="text-[14px] font-medium text-mist">{title}</div>
        {hint && <div className="mt-0.5 text-[12px] text-faint">{hint}</div>}
      </div>
      {children}
    </div>
  )
}
