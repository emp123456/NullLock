import { useApp } from '../state'
import type { View } from '../types'
import { Chip } from './ui'
import {
  IconFolder,
  IconKey,
  IconLock,
  IconQueue,
  IconShield,
  IconTimer,
} from './Icons'

const NAV: { id: View; label: string; icon: typeof IconLock }[] = [
  { id: 'vaults', label: 'Cofres', icon: IconLock },
  { id: 'files', label: 'Arquivos', icon: IconFolder },
  { id: 'queue', label: 'Fila de trancamento', icon: IconQueue },
]

function Brand() {
  return (
    <div className="flex items-center gap-2.5 border-b border-accent/10 px-5 pb-4">
      <div className="flex h-9 w-9 shrink-0 items-center justify-center rounded-[10px] bg-gradient-to-br from-accent to-accent-deep shadow-[0_0_14px_rgba(139,92,246,0.4)]">
        <svg viewBox="0 0 24 24" className="h-4.5 w-4.5" fill="none" stroke="white" strokeWidth="2.2" strokeLinecap="round" strokeLinejoin="round">
          <rect x="5" y="10.5" width="14" height="9" rx="2.5" />
          <path d="M8.5 10.5V8a3.5 3.5 0 0 1 7 0v2.5" />
          <circle cx="12" cy="15" r="1.3" fill="white" stroke="none" />
        </svg>
      </div>
      <div className="min-w-0 leading-tight">
        <div className="brand-gradient !text-[13.5px]">NullLock</div>
        <div className="text-[10.5px] uppercase tracking-[0.08em] text-faint">
          cofre local
        </div>
      </div>
    </div>
  )
}

export default function Sidebar() {
  const {
    view,
    setView,
    pending,
    entries,
    memoryLocked,
    autoRelockMinutes,
    openPanicSet,
    openWipe,
    openAutoRelock,
    version,
  } = useApp()

  const vaultCount = entries.filter((e) => e.is_vault).length

  return (
    <aside className="flex w-[250px] shrink-0 flex-col border-r border-accent/10 bg-[linear-gradient(180deg,rgba(139,92,246,0.04),transparent_260px)] py-4">
      <Brand />

      <nav className="mt-4 px-3">
        <div className="section-label px-3 pb-2">Operações</div>
        <div className="space-y-1">
          {NAV.map(({ id, label, icon: Icon }) => {
            const active = view === id
            const badge = id === 'queue' ? pending.length : id === 'vaults' ? vaultCount : 0
            return (
              <button
                key={id}
                onClick={() => setView(id)}
                className={`flex w-full items-center gap-2.5 rounded-[10px] px-3 py-2.5 text-[13px] font-medium transition ${
                  active
                    ? 'border border-accent/25 bg-accent/10 text-mist'
                    : 'border border-transparent text-dim hover:bg-white/[0.04] hover:text-mist'
                }`}
              >
                <Icon className={`h-[17px] w-[17px] ${active ? 'text-accent' : 'text-faint'}`} />
                <span className="truncate">{label}</span>
                <span
                  className={`ml-auto rounded-full px-2 py-0.5 font-mono text-[10px] font-semibold ${
                    badge > 0
                      ? active
                        ? 'bg-accent-strong text-white'
                        : 'bg-accent/10 text-accent'
                      : 'text-faint/50'
                  }`}
                >
                  {badge}
                </span>
              </button>
            )
          })}
        </div>
      </nav>

      <div className="mt-6 px-3">
        <div className="section-label px-3 pb-2">Segurança</div>
        <div className="space-y-1.5 px-3">
          {memoryLocked && (
            <div className="glass flex items-center gap-2 rounded-[10px] px-3 py-2.5">
              <IconShield className="h-[17px] w-[17px] text-accent" />
              <div className="leading-tight">
                <div className="text-[12.5px] font-medium text-mist">Memória</div>
                <div className="text-[11px] text-faint">páginas presas na RAM</div>
              </div>
              <span className="ml-auto">
                <Chip ok>ok</Chip>
              </span>
            </div>
          )}

          <div className="space-y-0.5">
            <button
              onClick={openAutoRelock}
              className="flex w-full items-center gap-2.5 rounded-[10px] px-3 py-2 text-[12.5px] text-dim transition hover:bg-white/[0.04] hover:text-mist"
            >
              <IconTimer className="h-4 w-4 text-faint" />
              Auto-trancamento
              <span
                className={`ml-auto rounded-full px-2 py-0.5 font-mono text-[10px] ${
                  autoRelockMinutes > 0
                    ? 'bg-accent/15 text-accent'
                    : 'bg-white/5 text-faint'
                }`}
                title="Tempo de inatividade para re-trancar os cofres"
              >
                {autoRelockMinutes > 0 ? `${autoRelockMinutes}min` : 'off'}
              </span>
            </button>
            <button
              onClick={openPanicSet}
              className="flex w-full items-center gap-2.5 rounded-[10px] px-3 py-2 text-[12.5px] text-dim transition hover:bg-white/[0.04] hover:text-mist"
            >
              <IconKey className="h-4 w-4 text-faint" />
              Definir senha de pânico
            </button>
            <button
              onClick={openWipe}
              className="flex w-full items-center gap-2.5 rounded-[10px] px-3 py-2 text-[12.5px] text-dim transition hover:bg-danger/10 hover:text-danger"
            >
              <IconShield className="h-4 w-4 text-faint" />
              Modo pânico · wipe
            </button>
          </div>
        </div>
      </div>

      <div className="mt-auto px-5">
        <div className="glass rounded-[12px] bg-gradient-to-br from-accent/10 to-transparent p-3">
          <div className="text-[11px] font-medium text-accent">Sem nuvem</div>
          <div className="mt-0.5 text-[11px] leading-relaxed text-faint">
            O cofre é um arquivo local. Nada sai da sua máquina enquanto a janela estiver aberta.
          </div>
        </div>
        <div className="mt-3 flex items-center justify-between px-1 text-[10.5px] text-faint">
          <span>NullLock v{version || '0.1.0'}</span>
          <span className="font-mono">MIT</span>
        </div>
      </div>
    </aside>
  )
}
