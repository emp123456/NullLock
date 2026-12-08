import { useState } from 'react'
import { useApp } from '../../state'
import { Button, ErrorBox, Field, Modal, PasswordInput, TextInput, Toggle } from '../ui'

export function PanicSetModal() {
  const { modal, runPanicSet, closeModal, busy } = useApp()
  const [pw, setPw] = useState('')
  const [pw2, setPw2] = useState('')
  const [error, setError] = useState<string | null>(null)

  if (!modal || modal.type !== 'panic-set') return null

  const submit = () => {
    setError(null)
    if (pw.length < 4) {
      setError('escolha uma senha com pelo menos 4 caracteres')
      return
    }
    if (pw !== pw2) {
      setError('as senhas não conferem')
      return
    }
    void runPanicSet(pw, pw2)
  }

  return (
    <Modal
      title="🔑 Senha de pânico"
      sub="Exigida pelo `wipe`. Grava só o hash Argon2id em ~/.config/nullock/panic.key (perms 0600)."
      onClose={closeModal}
    >
      <div className="rounded-[10px] border border-amber/20 bg-amber/8 px-3 py-2.5 text-[12px] leading-relaxed text-amber">
        Se você esquecer esta senha, não há recuperação — e o modo pânico fica
        inutilizável. Guarde-a com o mesmo cuidado da senha do cofre.
      </div>
      <Field label="Senha de pânico">
        <PasswordInput value={pw} onChange={(e) => setPw(e.target.value)} placeholder="••••••••" />
      </Field>
      <Field label="Repita a senha de pânico">
        <PasswordInput value={pw2} onChange={(e) => setPw2(e.target.value)} placeholder="••••••••" />
      </Field>
      <ErrorBox text={error} />
      <div className="flex items-center justify-end gap-2 pt-1">
        <Button tone="ghost" onClick={closeModal}>
          Cancelar
        </Button>
        <Button onClick={submit} disabled={busy}>
          Configurar
        </Button>
      </div>
    </Modal>
  )
}

export function WipeModal() {
  const { modal, cwd, runWipe, closeModal, busy } = useApp()
  const [dir, setDir] = useState('')
  const [recursive, setRecursive] = useState(true)
  const [del, setDel] = useState(false)
  const [pw, setPw] = useState('')
  const [confirm, setConfirm] = useState(false)
  const [error, setError] = useState<string | null>(null)

  if (!modal || modal.type !== 'wipe') return null

  const submit = () => {
    setError(null)
    if (!confirm) {
      setError('marque a confirmação para destruir os cabeçalhos')
      return
    }
    if (pw.length === 0) {
      setError('informe a senha de pânico')
      return
    }
    void runWipe(dir, recursive, del, pw)
  }

  return (
    <Modal
      title="🧯 Modo pânico"
      sub="Destrói os cabeçalhos dos cofres .nullock — recuperação matematicamente impossível."
      onClose={closeModal}
    >
      <div className="rounded-[10px] border border-danger/25 bg-danger/8 px-3 py-2.5 text-[12px] leading-relaxed text-danger">
        Irreversível. Todo bloco .nullock encontrado perde o cabeçalho em
        milissegundos e nunca mais poderá ser destrancado.
      </div>
      <Field label="Diretório" hint="vazio = pasta atual">
        <TextInput
          value={dir}
          onChange={(e) => setDir(e.target.value)}
          placeholder={cwd}
        />
      </Field>
      <div className="space-y-1">
        <Toggle
          checked={recursive}
          onChange={setRecursive}
          label="Varrer subpastas recursivamente"
          hint="-r"
        />
        <Toggle
          checked={del}
          onChange={setDel}
          label="Remover os cofres após destruir o cabeçalho"
          hint="-d"
        />
      </div>
      <Field label="Senha de pânico">
        <PasswordInput value={pw} onChange={(e) => setPw(e.target.value)} placeholder="••••••••" />
      </Field>
      <Toggle
        checked={confirm}
        onChange={setConfirm}
        label="Entendi que isto é irreversível"
      />
      <ErrorBox text={error} />
      <div className="flex items-center justify-end gap-2 pt-1">
        <Button tone="ghost" onClick={closeModal}>
          Cancelar
        </Button>
        <Button tone="danger" onClick={submit} disabled={busy}>
          🧯 Destruir cabeçalhos
        </Button>
      </div>
    </Modal>
  )
}