import { useMemo } from 'react'
import { useApp } from '../state'
import {
  IconCopy,
  IconExternal,
  IconFolder,
  IconGhost,
  IconInfo,
  IconLock,
  IconRefresh,
  IconUnlock,
  IconUp,
} from '../components/Icons'
import { EmptyState } from '../components/ui'

function humanSize(bytes: number) {
  const UNITS = ['B', 'KiB', 'MiB', 'GiB', 'TiB']
  let v = bytes
  let u = 0
  while (v >= 1024 && u < UNITS.length - 1) {
    v /= 1024
    u += 1
  }
  return `${v.toFixed(1)} ${UNITS[u]}`
}

export default function FilesView() {
  const {
    cwd,
    isRoot,
    entries,
    selected,
    toggleSelect,
    clearSelection,
    goUp,
    refresh,
    navigate,
    openDir,
    enqueue,
    setView,
    openAction,
    fetchInfo,
    query,
  } = useApp()

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase()
    if (!q) return entries
    return entries.filter((e) => e.name.toLowerCase().includes(q))
  }, [entries, query])

  const selectedList = useMemo(
    () => entries.filter((e) => selected.has(e.path)),
    [entries, selected],
  )
  const selectedNonVault = selectedList.filter((e) => !e.is_vault)
  const selectedVaults = selectedList.filter((e) => e.is_vault)

  const queueSelected = () => {
    if (selectedNonVault.length === 0) return
    enqueue(
      selectedNonVault.map((e) => ({ path: e.path, is_dir: e.is_dir, name: e.name })),
    )
    clearSelection()
    setView('queue')
  }

  const crumbs = useMemo(() => {
    const parts = cwd.split('/').filter(Boolean)
    const acc: { label: string; path: string }[] = []
    for (let i = 0; i < parts.length; i++) {
      const path = '/' + parts.slice(0, i + 1).join('/')
      acc.push({ label: parts[i], path })
    }
    return acc
  }, [cwd])

  return (
    <div className="animate-fade-up flex h-full min-h-0 flex-col">
      {/* Toolbar */}
      <div className="mb-3 flex flex-wrap items-center gap-2">
        <button
          onClick={goUp}
          disabled={isRoot}
          className="rounded-[10px] border border-accent/20 bg-white/[0.02] p-2 text-dim transition hover:border-accent/40 hover:text-mist disabled:opacity-40"
          title="Pasta acima"
        >
          <IconUp className="h-4 w-4" />
        </button>
        <button
          onClick={() => void refresh()}
          className="rounded-[10px] border border-accent/20 bg-white/[0.02] p-2 text-dim transition hover:border-accent/40 hover:text-mist"
          title="Atualizar"
        >
          <IconRefresh className="h-4 w-4" />
        </button>
        <button
          onClick={() => openDir(cwd)}
          className="rounded-[10px] border border-accent/20 bg-white/[0.02] p-2 text-dim transition hover:border-accent/40 hover:text-mist"
          title="Abrir no gerenciador de arquivos"
        >
          <IconExternal className="h-4 w-4" />
        </button>

        <div className="flex min-w-0 flex-1 items-center gap-1 overflow-hidden rounded-[10px] border border-accent/20 bg-ink3/60 px-3 py-1.5 font-mono text-[11.5px] text-dim">
          <span className="text-faint">~/</span>
          {crumbs.map((c, i) => (
            <span key={c.path} className="flex min-w-0 items-center gap-1">
              {i > 0 && <span className="text-faint">/</span>}
              <button
                onClick={() => navigate(c.path)}
                className="max-w-[180px] truncate rounded px-1 py-0.5 transition hover:bg-white/5 hover:text-accent"
                title={c.path}
              >
                {c.label || '/'}
              </button>
            </span>
          ))}
        </div>

        <div className="ml-auto flex items-center gap-2">
          {selectedList.length > 0 && (
            <>
              {selectedNonVault.length > 0 && (
                <button
                  onClick={queueSelected}
                  className="flex items-center gap-1.5 rounded-[10px] bg-gradient-to-br from-accent to-accent-deep px-3.5 py-2 text-[12.5px] font-medium text-white shadow-accent transition hover:brightness-110 active:scale-[0.97]"
                >
                  <IconLock className="h-3.5 w-3.5" />
                  Trancar {selectedNonVault.length}
                </button>
              )}
              {selectedVaults.map((v) => (
                <div
                  key={v.path}
                  className="flex items-center gap-1 rounded-[10px] border border-accent/25 bg-accent/10 px-1.5 py-1"
                >
                  <button
                    title="Destrancar"
                    onClick={() => openAction(v, 'unlock')}
                    className="rounded-md p-1.5 text-accent transition hover:bg-accent/15"
                  >
                    <IconUnlock className="h-4 w-4" />
                  </button>
                  <button
                    title="Executar fantasma"
                    onClick={() => openAction(v, 'run')}
                    className="rounded-md p-1.5 text-accent transition hover:bg-accent/15"
                  >
                    <IconGhost className="h-4 w-4" />
                  </button>
                  <button
                    title="Copiar texto"
                    onClick={() => openAction(v, 'copy')}
                    className="rounded-md p-1.5 text-accent transition hover:bg-accent/15"
                  >
                    <IconCopy className="h-4 w-4" />
                  </button>
                  <button
                    title="Metadados"
                    onClick={() => void fetchInfo(v.path)}
                    className="rounded-md p-1.5 text-accent transition hover:bg-accent/15"
                  >
                    <IconInfo className="h-4 w-4" />
                  </button>
                </div>
              ))}
              <button
                onClick={clearSelection}
                className="rounded-[10px] border border-white/10 px-3 py-2 text-[12.5px] text-dim transition hover:border-accent/30 hover:text-mist"
              >
                Limpar
              </button>
            </>
          )}
        </div>
      </div>

      {/* Lista */}
      {filtered.length === 0 ? (
        <EmptyState
          icon={<IconFolder className="h-6 w-6" />}
          title="Pasta vazia"
          hint="Nada para listar aqui."
        />
      ) : (
        <div className="min-h-0 flex-1 overflow-y-auto pb-4">
          <div className="space-y-1">
            {filtered.map((e) => {
              const on = selected.has(e.path)
              return (
                <div
                  key={e.path}
                  onClick={() => toggleSelect(e)}
                  onDoubleClick={() => {
                    if (e.is_dir) navigate(e.path)
                  }}
                  className={`group flex cursor-pointer items-center gap-3 rounded-xl border px-3 py-2.5 transition ${
                    on
                      ? 'border-accent/30 bg-accent/10'
                      : 'border-transparent hover:border-accent/15 hover:bg-white/[0.03]'
                  }`}
                >
                  <span
                    className={`flex h-4 w-4 shrink-0 items-center justify-center rounded border transition ${
                      on ? 'border-accent bg-accent-strong' : 'border-faint/50'
                    }`}
                  >
                    {on && (
                      <svg viewBox="0 0 12 12" className="h-2.5 w-2.5" fill="none" stroke="white" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
                        <path d="M2.5 6.5 5 9l4.5-6" />
                      </svg>
                    )}
                  </span>

                  <div
                    className={`flex h-9 w-9 shrink-0 items-center justify-center rounded-lg ${
                      e.is_vault
                        ? 'bg-gradient-to-br from-accent/25 to-accent-deep/25 text-accent'
                        : 'bg-white/[0.04] text-dim'
                    }`}
                  >
                    {e.is_vault ? (
                      <IconLock className="h-4.5 w-4.5" />
                    ) : e.is_dir ? (
                      <IconFolder className="h-4.5 w-4.5" />
                    ) : (
                      <span className="text-[15px]">📄</span>
                    )}
                  </div>

                  <div className="min-w-0 flex-1">
                    <div
                      className={`truncate text-[13.5px] ${e.is_vault ? 'font-medium text-accent' : 'text-mist'}`}
                      title={e.path}
                    >
                      {e.name}
                    </div>
                    <div className="text-[11px] text-faint">
                      {e.is_dir
                        ? `pasta · ${e.items} item(ns)`
                        : e.is_vault
                          ? `bloco .nullock · ${humanSize(e.size)}`
                          : `arquivo · ${humanSize(e.size)}`}
                    </div>
                  </div>

                  {e.is_dir && (
                    <button
                      onClick={(ev) => {
                        ev.stopPropagation()
                        navigate(e.path)
                      }}
                      className="rounded-md p-1.5 text-faint opacity-0 transition hover:bg-white/5 hover:text-mist group-hover:opacity-100"
                      title="Entrar na pasta"
                    >
                      <IconExternal className="h-4 w-4" />
                    </button>
                  )}
                </div>
              )
            })}
          </div>
        </div>
      )}
    </div>
  )
}