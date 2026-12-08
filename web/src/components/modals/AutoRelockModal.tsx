import { useApp } from '../../state'
import { Button, Modal } from '../ui'
import { IconTimer } from '../Icons'

const OPTIONS: { value: number; label: string }[] = [
  { value: 0, label: 'Nunca' },
  { value: 1, label: '1 min' },
  { value: 3, label: '3 min' },
  { value: 5, label: '5 min' },
  { value: 10, label: '10 min' },
  { value: 30, label: '30 min' },
  { value: 60, label: '60 min' },
]

export default function AutoRelockModal() {
  const { modal, autoRelockMinutes, applyAutoRelock, closeModal } = useApp()

  if (!modal || modal.type !== 'auto-relock') return null

  return (
    <Modal
      title="⏱ Auto-trancamento"
      sub="Re-tranca automaticamente os cofres destrancados após o tempo escolhido sem atividade."
      onClose={closeModal}
    >
      <div className="grid grid-cols-2 gap-2">
        {OPTIONS.map((o) => {
          const active = autoRelockMinutes === o.value
          return (
            <button
              key={o.value}
              onClick={() => {
                void applyAutoRelock(o.value)
                closeModal()
              }}
              className={`flex items-center justify-between rounded-[10px] border px-3 py-2.5 text-[13px] font-medium transition ${
                active
                  ? 'border-accent/50 bg-accent/15 text-accent'
                  : 'border-accent/15 text-dim hover:border-accent/30 hover:bg-white/[0.04]'
              }`}
            >
              <span className="flex items-center gap-2">
                <IconTimer className="h-4 w-4" />
                {o.label}
              </span>
              {active && <span className="text-[10.5px] text-accent">atual</span>}
            </button>
          )
        })}
      </div>

      <div className="mt-3 rounded-[10px] border border-white/5 bg-ink3/50 px-3 py-2.5 text-[11.5px] leading-relaxed text-faint">
        Enquanto houver cofres destrancados, a senha de cada um fica retida em
        memória (processo Rust, apenas na sessão) para permitir o
        re-trancamento — some assim que o cofre é re-trancado ou o app fecha.
        Ao fechar a janela, todos os cofres abertos são re-trancados
        automaticamente, sem pedir a senha de novo.
      </div>

      <div className="mt-3 flex items-center justify-end">
        <Button tone="ghost" onClick={closeModal}>
          Fechar
        </Button>
      </div>
    </Modal>
  )
}