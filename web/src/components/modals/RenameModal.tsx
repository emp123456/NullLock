import { useEffect, useState } from 'react'
import { useApp } from '../../state'
import { Button, Field, Modal, TextInput } from '../ui'

export default function RenameModal() {
  const { modal, aliases, setAlias, closeModal } = useApp()
  const [value, setValue] = useState('')

  useEffect(() => {
    if (modal?.type === 'rename') {
      setValue(aliases[modal.target.path] ?? modal.target.name)
    }
  }, [modal, aliases])

  if (!modal || modal.type !== 'rename') return null
  const { target } = modal

  const submit = () => {
    void setAlias(target.path, value.trim())
    closeModal()
  }

  return (
    <Modal
      title="Nome amigável"
      sub="Apelido local para o bloco — não é um segredo e não altera o cofre."
      onClose={closeModal}
    >
      <Field label="Nome exibido" hint="vazio remove o apelido">
        <TextInput
          value={value}
          onChange={(e) => setValue(e.target.value)}
          placeholder={target.name}
          autoFocus
          onKeyDown={(e) => {
            if (e.key === 'Enter') submit()
          }}
        />
      </Field>
      <div className="rounded-[10px] border border-accent/15 bg-ink3/50 px-3 py-2 font-mono text-[11px] text-faint">
        {target.path}
      </div>
      <div className="flex items-center justify-end gap-2 pt-1">
        <Button tone="ghost" onClick={closeModal}>
          Cancelar
        </Button>
        <Button onClick={submit}>Salvar</Button>
      </div>
    </Modal>
  )
}