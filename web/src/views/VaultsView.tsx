import { useMemo } from 'react'
import { useApp } from '../state'
import type { Entry } from '../types'
import {
  IconCopy,
  IconGhost,
  IconInfo,
  IconLock,
  IconRename,
  IconTrash,
  IconUnlock,
} from '../components/Icons'
import { EmptyState } from '../components/ui'

function ActionBtn({
  title,
  onClick,
  danger,
  children,
}: {
  title: string
  onClick: () => void
  danger?: boolean
  children: React.ReactNode
}) {
  return (
    <button
      title={title}
      onClick={onClick}
      className={`rounded-lg border border-transparent p-2 transition ${
        danger
          ? 'text-faint hover:border-danger/30 hover:bg-danger/10 hover:text-danger'
          : 'text-faint hover:border-accent/25 hover:bg-accent/10 hover:text-accent'
      }`}
    >
      {children}
    </button>
  )
}

export default function VaultsView() {
  const { entries, aliases, query, setView, openAction, openRename, fetchInfo, quickRelock } =
    useApp()

  const vaults = useMemo(() => {
    const q = query.trim().toLowerCase()
    const byName = new Map(entries.map((e) => [e.name, e]))
    const list = entries
      .filter((e) => e.is_vault)
      .map((e) => {
        const base = e.name.endsWith('.nullock')
          ? e.name.slice(0, -'.nullock'.length)
          : e.name
        const counter = byName.get(base) ?? null
        // Se o arquivo/pasta original existe ao lado do cofre, ele já foi
        // destrancado — o mesmo botão passa a re-trancar.
        return { entry: e, label: aliases[e.path] ?? e.name, counter, unlocked: counter !== null }
      })
    list.sort((a, b) => a.label.localeCompare(b.label))
    if (!q) return list
    return list.filter(
      (v) => v.label.toLowerCase().includes(q) || v.entry.path.toLowerCase().includes(q),
    )
  }, [entries, aliases, query])

  const count = entries.filter((e) => e.is_vault).length

  return (
    <div className="animate-fade-up">
      <div className="mb-4 flex items-center justify-between">
        <div className="text-[12px] text-faint">
          {vaults.length} bloco(s) em <span className="font-mono text-dim">{entries.length ? 'pasta atual' : '—'}</span>
        </div>
      </div>

      {vaults.length === 0 ? (
        <EmptyState
          icon={<IconLock className="h-6 w-6" />}
          title={count === 0 ? 'Nenhum cofre nesta pasta' : 'Nenhum resultado para a busca'}
          hint={
            count === 0
              ? 'Navegue até uma pasta com blocos .nullock ou trance arquivos novos.'
              : 'Tente outro termo na busca acima.'
          }
        >
          {count === 0 && (
            <button
              onClick={() => setView('files')}
              className="mt-1 rounded-[10px] bg-gradient-to-br from-accent to-accent-deep px-4 py-2 text-[13px] font-medium text-white shadow-accent transition hover:brightness-110"
            >
              Escolher arquivos para trancar
            </button>
          )}
        </EmptyState>
      ) : (
        <div className="grid grid-cols-1 gap-2.5 xl:grid-cols-2">
          {vaults.map(({ entry, label, counter, unlocked }) => (
            <VaultCard
              key={entry.path}
              entry={entry}
              label={label}
              unlocked={unlocked}
              onAction={async (kind) => {
                // Re-trancar sem pedir a senha de novo: o backend a retém em
                // memória enquanto o cofre estiver aberto nesta sessão. Se a
                // senha não estiver mais retida, cai no modal com senha.
                if (kind === 'relock') {
                  const done = await quickRelock(entry.path)
                  if (done) return
                }
                openAction(kind === 'relock' && counter ? counter : entry, kind)
              }}
              onInfo={() => void fetchInfo(entry.path)}
              onRename={() => openRename(entry)}
            />
          ))}
        </div>
      )}
    </div>
  )
}

function VaultCard({
  entry,
  label,
  unlocked,
  onAction,
  onInfo,
  onRename,
}: {
  entry: Entry
  label: string
  unlocked: boolean
  onAction: (kind: 'unlock' | 'run' | 'copy' | 'relock' | 'delete') => void
  onInfo: () => void
  onRename: () => void
}) {
  const human = useMemo(() => {
    const UNITS = ['B', 'KiB', 'MiB', 'GiB', 'TiB']
    let v = entry.size
    let u = 0
    while (v >= 1024 && u < UNITS.length - 1) {
      v /= 1024
      u += 1
    }
    return `${v.toFixed(1)} ${UNITS[u]}`
  }, [entry.size])

  return (
    <div className="group glass flex items-center gap-3.5 rounded-2xl p-3.5 transition hover:-translate-y-0.5 hover:border-accent/30">
      <div className="flex h-11 w-11 shrink-0 items-center justify-center rounded-xl bg-gradient-to-br from-accent/30 to-accent-deep/30 text-accent shadow-[0_0_16px_rgba(139,92,246,0.25)]">
        <IconLock className="h-5 w-5" />
      </div>
      <div className="min-w-0 flex-1">
        <div className="truncate text-[14px] font-medium text-accent">{label}</div>
        <div className="truncate font-mono text-[11px] text-faint" title={entry.path}>
          {entry.path}
        </div>
        <div className="mt-0.5 text-[11px] text-faint">
          bloco .nullock · {human}
          {unlocked && (
            <span className="ml-1.5 rounded border border-good/25 bg-good/10 px-1 py-px text-[9.5px] uppercase tracking-wide text-good">
              destrancado
            </span>
          )}
        </div>
      </div>
      <div className="flex shrink-0 items-center gap-0.5 opacity-60 transition group-hover:opacity-100">
        {unlocked ? (
          <ActionBtn title="Trancar novamente" onClick={() => onAction('relock')}>
            <IconLock className="h-4 w-4" />
          </ActionBtn>
        ) : (
          <ActionBtn title="Destrancar" onClick={() => onAction('unlock')}>
            <IconUnlock className="h-4 w-4" />
          </ActionBtn>
        )}
        <ActionBtn title="Executar fantasma (RAM)" onClick={() => onAction('run')}>
          <IconGhost className="h-4 w-4" />
        </ActionBtn>
        <ActionBtn title="Copiar texto (clipboard 15 s)" onClick={() => onAction('copy')}>
          <IconCopy className="h-4 w-4" />
        </ActionBtn>
        <ActionBtn title="Metadados" onClick={onInfo}>
          <IconInfo className="h-4 w-4" />
        </ActionBtn>
        <ActionBtn title="Nome amigável" onClick={onRename}>
          <IconRename className="h-4 w-4" />
        </ActionBtn>
        <ActionBtn title="Apagar bloco (shred)" onClick={() => onAction('delete')} danger>
          <IconTrash className="h-4 w-4" />
        </ActionBtn>
      </div>
    </div>
  )
}
