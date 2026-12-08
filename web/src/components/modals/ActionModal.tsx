import { useState } from 'react'
import { useApp } from '../../state'
import type { ActionKind } from '../../types'
import { IconCopy, IconLock, IconRun, IconTrash, IconUnlock } from '../Icons'
import { Button, ErrorBox, Field, Modal, PasswordInput, TextInput, Toggle } from '../ui'

const ACTION_HEAD: Record<ActionKind, { title: string; desc: string }> = {
  unlock: {
    title: '🔓 Destrancar',
    desc: 'Restaura o arquivo/pasta original a partir do bloco .nullock.',
  },
  relock: {
    title: '🔒 Trancar novamente',
    desc: 'Re-tranca o arquivo/pasta restaurado no bloco .nullock, usando a senha original.',
  },
  run: {
    title: '👻 Executar na RAM',
    desc: 'Roda o executável/script direto da memória (tmpfs) e zera todo rastro ao encerrar.',
  },
  copy: {
    title: '📋 Copiar texto',
    desc: 'Leva o conteúdo de texto ao clipboard — apagado automaticamente após 15 s.',
  },
  delete: {
    title: '🗑 Apagar bloco',
    desc: 'Confirma a senha e apaga o .nullock (com shred). Se o original ainda não estiver liberado ao lado, ele é restaurado antes.',
  },
}

export default function ActionModal() {
  const { modal, runAction, closeModal, busy, requestCancel } = useApp()
  const [pw, setPw] = useState('')
  const [dest, setDest] = useState('')
  const [force, setForce] = useState(false)
  const [args, setArgs] = useState('')
  const [error, setError] = useState<string | null>(null)

  if (!modal || modal.type !== 'action') return null
  const { entry, action } = modal.target
  const head = ACTION_HEAD[action]
  const runningGhost = action === 'run' && busy

  const submit = async () => {
    setError(null)
    if (pw.length === 0) {
      setError('informe a senha do bloco')
      return
    }
    if (runningGhost) {
      requestCancel()
      return
    }
    const t = modal.target
    const darwin = pw
    setPw('')
    setDest('')
    setForce(false)
    setArgs('')
    if (action === 'run') {
      await runAction(t, darwin, dest, force, args)
      closeModal()
    } else {
      closeModal()
      void runAction(t, darwin, dest, force, args)
    }
  }

  return (
    <Modal title={head.title} sub={head.desc} onClose={closeModal}>
      {runningGhost && (
        <>
          <div className="rounded-[10px] border border-accent/25 bg-accent/10 px-3 py-2.5 text-[12px] text-accent">
            👻 Fantasma em execução — a saída escorre no console abaixo. Rastro
            será zerado ao encerrar.
          </div>
          <Button tone="danger" onClick={requestCancel} className="w-full">
            ⏹ Cancelar fantasma
          </Button>
          <div className="flex items-center justify-end">
            <Button tone="ghost" onClick={closeModal}>
              Fechar janela
            </Button>
          </div>
        </>
      )}

      {!runningGhost && (
        <>
          <div className="rounded-[10px] border border-accent/15 bg-ink3/50 px-3 py-2.5">
            <div className="truncate font-mono text-[11.5px] text-accent" title={entry.path}>
              {entry.path}
            </div>
            {action === 'copy' && (
              <div className="mt-0.5 text-[11px] text-faint">
                só funciona com texto UTF-8 (chaves, credenciais, anotações)
              </div>
            )}
            {action === 'relock' && (
              <div className="mt-0.5 text-[11px] text-faint">
                o original restaurado será destruído e re-cifrado no mesmo bloco
              </div>
            )}
            {action === 'delete' && (
              <div className="mt-1 rounded border border-danger/25 bg-danger/10 px-2 py-1 text-[11px] text-danger">
                ⚠ irrecuperável: o bloco será sobrescrito e apagado. Confirme a
                senha para prosseguir.
              </div>
            )}
          </div>

          <Field label="Senha do cofre">
            <PasswordInput value={pw} onChange={(e) => setPw(e.target.value)} placeholder="••••••••" />
          </Field>

          {action === 'unlock' && (
            <>
              <Field label="Destino" hint="vazio = ao lado do cofre (onde o original estava)">
                <TextInput
                  value={dest}
                  onChange={(e) => setDest(e.target.value)}
                  placeholder={entry.is_dir ? 'ex.: ./restaurado' : 'ex.: ./saida ou arquivo.ext'}
                />
              </Field>
              <Toggle
                checked={force}
                onChange={setForce}
                label="Sobrescrever se existir"
                hint="--force: substitui o destino já existente"
              />
            </>
          )}

          {action === 'run' && (
            <Field label="Argumentos" hint="separados por espaço, repassados ao processo">
              <TextInput
                value={args}
                onChange={(e) => setArgs(e.target.value)}
                placeholder="-h 0.0.0.0 --port 8080"
              />
            </Field>
          )}

          <ErrorBox text={error} />

          <div className="flex items-center justify-end gap-2 pt-1">
            <Button tone="ghost" onClick={closeModal}>
              Cancelar
            </Button>
            <Button onClick={() => void submit()} disabled={busy}>
              {action === 'unlock' && <IconUnlock className="h-4 w-4" />}
              {action === 'relock' && <IconLock className="h-4 w-4" />}
              {action === 'run' && <IconRun className="h-4 w-4" />}
              {action === 'copy' && <IconCopy className="h-4 w-4" />}
              {action === 'delete' && <IconTrash className="h-4 w-4" />}
              {action === 'run' ? 'Executar' : action === 'copy' ? 'Copiar' : action === 'relock' ? 'Trancar' : action === 'delete' ? 'Apagar' : 'Destrancar'}
            </Button>
          </div>
        </>
      )}
    </Modal>
  )
}