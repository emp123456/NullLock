import { useRef, useState } from 'react'
import { useApp } from '../state'
import { api } from '../api'
import type { PendingItem } from '../types'
import { IconFolder, IconLock, IconQueue, IconX } from '../components/Icons'
import { Button, ErrorBox, Field, PasswordInput, ProgressBar, Toggle } from '../components/ui'

function fileToPending(f: File): PendingItem | null {
  const w = window.nullockWindow
  let path = ''
  if (w && typeof w.getPathForFile === 'function') {
    path = w.getPathForFile(f) ?? ''
  }
  if (!path) {
    const legacy = (f as unknown as { path?: string }).path
    if (legacy) path = legacy
  }
  if (!path) return null
  return { path, is_dir: false, name: f.name || path.split('/').pop() || path }
}

function Select({ className = '', ...props }: React.SelectHTMLAttributes<HTMLSelectElement>) {
  return (
    <select
      {...props}
      className={`w-full appearance-none rounded-[10px] border border-accent/20 bg-ink3/70 px-3 py-2 text-[13px] text-mist outline-none focus:border-accent/60 focus:ring-2 focus:ring-accent/20 ${className}`}
    >
      {props.children}
    </select>
  )
}

export default function QueueView() {
  const { pending, removePending, clearPending, busy, batch, runLock, enqueue, pushToast } = useApp()
  const [pw, setPw] = useState('')
  const [pw2, setPw2] = useState('')
  const [cipher, setCipher] = useState<'aes' | 'chacha'>('aes')
  const [keep, setKeep] = useState(false)
  const [noCompress, setNoCompress] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const [dragOver, setDragOver] = useState(false)
  // Contador de dragenter/dragleave: só desliga quando o cursor sai de fato
  // da área (evita o overlay piscando ao passar por cima de filhos).
  const dragDepth = useRef(0)

  const onDrop = async (e: React.DragEvent) => {
    e.preventDefault()
    e.stopPropagation()
    dragDepth.current = 0
    setDragOver(false)
    const files = Array.from(e.dataTransfer?.files ?? [])
    if (files.length === 0) return
    const paths = files.map(fileToPending).filter((p): p is PendingItem => p !== null).map((p) => p.path)
    if (paths.length === 0) {
      setError('não foi possível ler o caminho do(s) arquivo(s) arrastado(s)')
      return
    }
    setError(null)
    const r = await api.resolve(paths)
    if (r.ok && r.data && r.data.items.length > 0) {
      enqueue(r.data.items)
    } else {
      pushToast('err', r.message || 'nada foi enfileirado')
    }
  }

  const startLock = () => {
    setError(null)
    if (pending.length === 0) {
      setError('a fila está vazia')
      return
    }
    if (pw.length < 4) {
      setError('escolha uma senha com pelo menos 4 caracteres')
      return
    }
    if (pw !== pw2) {
      setError('as senhas não conferem')
      return
    }
    void runLock({
      items: pending.map((p) => ({ path: p.path, is_dir: p.is_dir })),
      keep,
      no_compress: noCompress,
      cipher,
      pw,
    })
  }

  const dropHandlers = {
    onDragEnter: (e: React.DragEvent) => {
      e.preventDefault()
      e.stopPropagation()
      dragDepth.current += 1
      setDragOver(true)
    },
    onDragOver: (e: React.DragEvent) => {
      e.preventDefault()
      e.stopPropagation()
    },
    onDragLeave: (e: React.DragEvent) => {
      e.preventDefault()
      e.stopPropagation()
      dragDepth.current = Math.max(0, dragDepth.current - 1)
      if (dragDepth.current === 0) setDragOver(false)
    },
    onDrop,
  }

  return (
    <div
      className={`relative flex h-full min-h-0 flex-col transition ${
        dragOver ? 'rounded-2xl ring-2 ring-accent/40' : ''
      }`}
      {...dropHandlers}
    >
      {dragOver && (
        <div className="pointer-events-none absolute inset-x-0 bottom-5 z-10 flex justify-center">
          <div className="flex items-center gap-2 rounded-full border border-accent/40 bg-ink2/95 px-4 py-2 text-[12.5px] font-medium text-accent shadow-card backdrop-blur-xl">
            <IconQueue className="h-4 w-4" />
            Solte para enfileirar
          </div>
        </div>
      )}

      {pending.length === 0 && !busy ? (
        <div className="animate-fade-up flex h-full items-center justify-center">
          <div className="flex max-w-md flex-col items-center gap-3 text-center">
            <div className="flex h-16 w-16 items-center justify-center rounded-2xl border border-dashed border-accent/30 bg-accent/5 text-accent">
              <IconQueue className="h-7 w-7" />
            </div>
            <div>
              <div className="text-[15px] font-medium text-mist">Fila vazia</div>
              <div className="mt-1 text-[12.5px] leading-relaxed text-faint">
                <span className="text-accent">Arraste arquivos e pastas aqui</span> para
                enfileirá-los, ou selecione na aba <span className="text-accent">Arquivos</span>{' '}
                e clique em <span className="text-accent">Trancar</span>. Tudo será trancado em
                lote com uma única senha.
              </div>
            </div>
          </div>
        </div>
      ) : (
        <div className="animate-fade-up mx-auto max-w-2xl space-y-4">
      {busy && batch ? (
        <div className="glass space-y-3 rounded-2xl p-5">
          <div className="flex items-center gap-2 text-[13px] font-medium text-mist">
            <IconLock className="h-4 w-4 text-accent" />
            Trancando lote…
          </div>
          <ProgressBar done={batch.done} total={batch.total} label={batch.label || 'processando'} />
          <div className="text-[11.5px] text-faint">
            Argon2id + AES-256-GCM · uma senha para o lote inteiro
          </div>
        </div>
      ) : (
        <>
          <div className="glass rounded-2xl p-5">
            <div className="mb-3 flex items-center justify-between">
              <div className="text-[13px] font-medium text-mist">
                Fila · {pending.length} item(ns)
              </div>
              <button
                onClick={clearPending}
                className="text-[11.5px] text-faint transition hover:text-danger"
              >
                esvaziar
              </button>
            </div>
            <div className="max-h-56 space-y-1.5 overflow-y-auto pr-1">
              {pending.map((p, i) => (
                <div
                  key={p.path}
                  className="flex items-center gap-3 rounded-[10px] border border-white/5 bg-white/[0.02] px-3 py-2"
                >
                  {p.is_dir ? (
                    <IconFolder className="h-4 w-4 shrink-0 text-dim" />
                  ) : (
                    <span className="shrink-0 text-[13px]">📄</span>
                  )}
                  <span className="min-w-0 flex-1 truncate text-[12.5px] text-mist" title={p.path}>
                    {p.name}
                  </span>
                  <span className="shrink-0 text-[10.5px] uppercase tracking-wide text-faint">
                    {p.is_dir ? 'pasta' : 'arquivo'}
                  </span>
                  <button
                    onClick={() => removePending(i)}
                    className="shrink-0 rounded-md p-1 text-faint transition hover:bg-white/5 hover:text-danger"
                    title="Remover da fila"
                  >
                    <IconX className="h-3.5 w-3.5" />
                  </button>
                </div>
              ))}
            </div>
          </div>

          <div className="glass space-y-4 rounded-2xl p-5">
            <div className="grid grid-cols-1 gap-4 sm:grid-cols-2">
              <Field label="Senha do cofre" hint="mín. 4 caracteres">
                <PasswordInput
                  value={pw}
                  onChange={(e) => setPw(e.target.value)}
                  placeholder="••••••••"
                />
              </Field>
              <Field label="Repita a senha">
                <PasswordInput
                  value={pw2}
                  onChange={(e) => setPw2(e.target.value)}
                  placeholder="••••••••"
                />
              </Field>
            </div>

            <div className="grid grid-cols-1 gap-4 sm:grid-cols-2">
              <Field label="Cifra">
                <Select value={cipher} onChange={(e) => setCipher(e.target.value as 'aes' | 'chacha')}>
                  <option value="aes">AES-256-GCM (padrão)</option>
                  <option value="chacha">ChaCha20-Poly1305</option>
                </Select>
              </Field>
              <div className="flex flex-col justify-center gap-1">
                <Toggle checked={keep} onChange={setKeep} label="Manter original" hint="--keep: não apaga o arquivo de origem" />
                <Toggle checked={noCompress} onChange={setNoCompress} label="Sem compressão" hint="--no-compress: para dados já aleatórios" />
              </div>
            </div>

            <ErrorBox text={error} />

            <div className="flex items-center justify-end gap-2">
              <Button onClick={startLock} disabled={busy || pending.length === 0}>
                <IconLock className="h-4 w-4" />
                Trancar {pending.length > 0 ? `${pending.length} item(ns)` : ''}
              </Button>
            </div>
            <p className="text-[11px] leading-relaxed text-faint">
              KDF Argon2id (64 MiB, 3 iterações). A senha fica só na memória e é
              zerada ao concluir — como no terminal.
            </p>
          </div>
        </>
      )}
        </div>
      )}
    </div>
  )
}