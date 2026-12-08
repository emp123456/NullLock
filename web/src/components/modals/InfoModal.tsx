import { useApp } from '../../state'
import { Button, Modal } from '../ui'

export default function InfoModal() {
  const { modal, closeModal } = useApp()
  if (!modal || modal.type !== 'info') return null

  return (
    <Modal
      title="🔍 Metadados do cofre"
      sub="Lê apenas o cabeçalho — o nome original permanece cifrado."
      onClose={closeModal}
    >
      <div className="space-y-1.5">
        {modal.rows.map((row) => (
          <div
            key={row.label}
            className="flex items-baseline gap-3 rounded-[10px] border border-white/5 bg-white/[0.02] px-3 py-2"
          >
            <span className="w-28 shrink-0 text-[11px] uppercase tracking-wide text-faint">
              {row.label}
            </span>
            <span className="min-w-0 flex-1 break-words font-mono text-[12px] text-mist">
              {row.value}
            </span>
          </div>
        ))}
      </div>
      <div className="flex items-center justify-end pt-1">
        <Button tone="ghost" onClick={closeModal}>
          Fechar
        </Button>
      </div>
    </Modal>
  )
}