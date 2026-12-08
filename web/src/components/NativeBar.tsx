import { useApp } from '../state'
import { Chip } from './ui'
import { IconShield } from './Icons'

declare global {
  interface Window {
    nullockWindow?: {
      minimize: () => void
      toggleMax: () => void
      close: () => void
      getPathForFile: (file: File) => string | undefined
    }
  }
}

function toggleFullscreen() {
  if (document.fullscreenElement) void document.exitFullscreen()
  else void document.documentElement.requestFullscreen()
}

function WindowControls() {
  const w = window.nullockWindow
  return (
    <div className="native-no-drag flex h-full items-center">
      <button
        title="Minimizar"
        aria-label="Minimizar"
        onClick={() => (w ? w.minimize() : undefined)}
        className="native-ctl"
      >
        <svg viewBox="0 0 24 24" width="14" height="14">
          <path d="M5 12h14" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" />
        </svg>
      </button>
      <button
        title="Maximizar / restaurar"
        aria-label="Maximizar / restaurar"
        onClick={() => (w ? w.toggleMax() : toggleFullscreen())}
        className="native-ctl"
      >
        <svg viewBox="0 0 24 24" width="12" height="12">
          <rect x="5.5" y="5.5" width="13" height="13" rx="2" stroke="currentColor" strokeWidth="1.4" />
        </svg>
      </button>
      <button
        title="Fechar"
        aria-label="Fechar"
        onClick={() => (w ? w.close() : window.close())}
        className="native-ctl native-close"
      >
        <svg viewBox="0 0 24 24" width="13" height="13">
          <path d="M6 6l12 12M18 6L6 18" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" />
        </svg>
      </button>
    </div>
  )
}

function Logo({ className = 'h-[18px] w-[18px]' }: { className?: string }) {
  return (
    <div
      className={`flex items-center justify-center rounded-[6px] bg-gradient-to-br from-accent to-accent-deep shadow-[0_0_10px_rgba(139,92,246,0.45)] ${className}`}
    >
      <svg viewBox="0 0 24 24" className="h-3 w-3" fill="none" stroke="white" strokeWidth="2.4" strokeLinecap="round" strokeLinejoin="round">
        <rect x="5" y="10.5" width="14" height="9" rx="2.5" />
        <path d="M8.5 10.5V8a3.5 3.5 0 0 1 7 0v2.5" />
        <circle cx="12" cy="15" r="1.3" fill="white" stroke="none" />
      </svg>
    </div>
  )
}

export default function NativeBar() {
  const { memoryLocked, online, version } = useApp()
  return (
    <header className="native-bar native-drag relative z-20 flex h-10 shrink-0 items-center gap-3 border-b border-accent/10 px-4">
      <div className="flex min-w-0 items-center gap-2.5">
        <Logo />
        <span className="brand-gradient">NullLock</span>
        <span className="hidden text-[11px] text-faint lg:block">cofre local · conhecimento zero</span>
      </div>

      <div className="native-no-drag mx-1 hidden h-4 w-px bg-white/10 sm:block" />

      {/* RAM travada: só aparece quando a proteção está ativa — sem aviso de falha */}
      <div className="native-no-drag ml-auto flex items-center gap-2">
        {memoryLocked && <Chip ok>RAM travada</Chip>}
        <Chip ok={online}>{online ? 'conectado' : 'desconectado'}</Chip>
        <span
          className="hidden items-center gap-1.5 rounded-full border border-white/5 bg-white/[0.03] px-2.5 py-1 font-mono text-[10.5px] text-faint xl:flex"
          title={`NullLock v${version || '0.1.0'}`}
        >
          <IconShield className="h-3.5 w-3.5 text-accent" />
          Argon2id · AES-256-GCM
        </span>
        <WindowControls />
      </div>
    </header>
  )
}
