import { AppProvider, useApp } from './state'
import type { View } from './types'
import NativeBar from './components/NativeBar'
import Sidebar from './components/Sidebar'
import Console from './components/Console'
import Toasts from './components/Toasts'
import { IconSearch } from './components/Icons'
import ActionModal from './components/modals/ActionModal'
import RenameModal from './components/modals/RenameModal'
import InfoModal from './components/modals/InfoModal'
import { PanicSetModal, WipeModal } from './components/modals/PanicModals'
import AutoRelockModal from './components/modals/AutoRelockModal'
import VaultsView from './views/VaultsView'
import FilesView from './views/FilesView'
import QueueView from './views/QueueView'

const VIEW_META: Record<View, { title: string; sub: string; search: boolean }> = {
  vaults: {
    title: 'Cofres',
    sub: 'Blocos .nullock da pasta atual — destranque, execute na RAM ou copie.',
    search: true,
  },
  files: {
    title: 'Arquivos',
    sub: 'Navegue pelas pastas e selecione o que entra na fila de trancamento.',
    search: true,
  },
  queue: {
    title: 'Fila de trancamento',
    sub: 'Uma senha para o lote inteiro. Argon2id + AES-256-GCM, como no terminal.',
    search: false,
  },
}

function Boot() {
  return (
    <div className="flex h-full flex-col items-center justify-center gap-5">
      <div className="flex h-16 w-16 items-center justify-center rounded-2xl bg-gradient-to-br from-accent to-accent-deep shadow-accent">
        <svg viewBox="0 0 24 24" className="h-8 w-8 animate-glow-pulse" fill="none" stroke="white" strokeWidth="2.2" strokeLinecap="round" strokeLinejoin="round">
          <rect x="5" y="10.5" width="14" height="9" rx="2.5" />
          <path d="M8.5 10.5V8a3.5 3.5 0 0 1 7 0v2.5" />
          <circle cx="12" cy="15" r="1.3" fill="white" stroke="none" />
        </svg>
      </div>
      <div className="flex gap-1.5">
        {[0, 1, 2].map((i) => (
          <span
            key={i}
            className="h-1.5 w-1.5 animate-glow-pulse rounded-full bg-accent"
            style={{ animationDelay: `${i * 0.18}s` }}
          />
        ))}
      </div>
      <div className="text-[13px] text-faint">conectando ao cofre local…</div>
    </div>
  )
}

function Shell() {
  const { ready, view, query, setQuery } = useApp()

  if (!ready) return <Boot />

  const meta = VIEW_META[view]

  return (
    <div className="relative flex h-full flex-col">
      <NativeBar />
      <div className="flex min-h-0 flex-1">
        <Sidebar />
        <main className="flex min-w-0 flex-1 flex-col">
          <div className="flex shrink-0 items-center gap-4 border-b border-accent/10 bg-white/[0.015] px-6 py-4">
            <div className="min-w-0">
              <h1 className="text-[17px] font-semibold tracking-tight text-mist">
                {meta.title}
              </h1>
              <p className="truncate text-[11.5px] text-faint">{meta.sub}</p>
            </div>
            {meta.search && (
              <div className="ml-auto flex w-64 items-center gap-2 rounded-[10px] border border-accent/20 bg-ink3/60 px-3 py-2 transition focus-within:border-accent/60 focus-within:ring-2 focus-within:ring-accent/20">
                <IconSearch className="h-4 w-4 shrink-0 text-faint" />
                <input
                  value={query}
                  onChange={(e) => setQuery(e.target.value)}
                  placeholder="Buscar…"
                  className="w-full bg-transparent text-[13px] text-mist outline-none placeholder:text-faint"
                />
                {query && (
                  <button
                    onClick={() => setQuery('')}
                    className="text-faint transition hover:text-mist"
                    title="Limpar busca"
                  >
                    ✕
                  </button>
                )}
              </div>
            )}
          </div>

          <div className="min-h-0 flex-1 overflow-y-auto px-6 py-5">
            {view === 'vaults' && <VaultsView />}
            {view === 'files' && <FilesView />}
            {view === 'queue' && <QueueView />}
          </div>

          <Console />
        </main>
      </div>

      <ActionModal />
      <RenameModal />
      <InfoModal />
      <PanicSetModal />
      <WipeModal />
      <AutoRelockModal />
      <Toasts />
    </div>
  )
}

export default function App() {
  return (
    <AppProvider>
      <div className="app-bg" />
      <div className="app-grid" />
      <div className="relative z-10 h-full">
        <Shell />
      </div>
    </AppProvider>
  )
}