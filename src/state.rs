//! Estado global do processo: tratamento de Ctrl+C (SIGINT) e registro dos
//! diretórios temporários que precisam ser zerados em caso de cancelamento.
//!
//! Garantia da spec: se o usuário cancelar no meio de uma operação, nenhuma
//! chave ou pedaço de arquivo desprotegido fica largado no disco.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::Mutex;

/// PID do processo fantasma em execução (0 se não houver).
pub static CHILD_PID: AtomicI32 = AtomicI32::new(0);
/// Marcado quando o usuário pressiona Ctrl+C.
pub static CANCELLED: AtomicBool = AtomicBool::new(false);
/// Diretórios temporários que devem ser zerados na saída.
pub static TEMP_DIRS: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
/// Quando `true`, as mensagens de terminal do `ui` são silenciadas (modo GUI:
/// a interface gráfica desenha seu próprio log; nada vaza para o terminal).
pub static QUIET: AtomicBool = AtomicBool::new(false);
/// `true` se as páginas do processo foram travadas na RAM (mlockall).
pub static MEMORY_LOCKED: AtomicBool = AtomicBool::new(false);
/// `true` quando a GUI está ativa (janela nativa ou servidor local): Ctrl+C
/// encerra o processo (a janela nativa é encerrada junto com o servidor).
pub static WEB_MODE: AtomicBool = AtomicBool::new(false);
/// Pedido de encerramento (SIGTERM do Electron, Ctrl+C na GUI, janela nativa
/// morta). O loop do servidor detecta, re-tranca os cofres abertos e encerra
/// de forma limpa — nunca deixa um cofre destrancado largado no disco.
pub static SHUTDOWN: AtomicBool = AtomicBool::new(false);

/// Instala o handler global de Ctrl+C.
pub fn install_handler() -> anyhow::Result<()> {
    ctrlc::set_handler(|| {
        let already = CANCELLED.load(Ordering::SeqCst);
        CANCELLED.store(true, Ordering::SeqCst);

        let pid = CHILD_PID.load(Ordering::SeqCst);
        if pid > 0 {
            // 1º Ctrl+C: SIGTERM. 2º Ctrl+C: SIGKILL (escalada).
            kill_child(pid, already);
        }
        // Zera diretórios temporários (best-effort) para não deixar rastro.
        cleanup_temp_dirs();

        // Na GUI o processo é um servidor local; em vez de sair na hora,
        // marca o encerramento e deixa o loop do servidor re-trancar os
        // cofres abertos e encerrar por conta própria. No CLI, o
        // comportamento de cancelamento continua o mesmo.
        if WEB_MODE.load(Ordering::SeqCst) {
            SHUTDOWN.store(true, Ordering::SeqCst);
        } else {
            std::process::exit(130);
        }
    })
    .map_err(|e| anyhow::anyhow!("não foi possível instalar o handler de Ctrl+C: {e}"))?;
    Ok(())
}

/// Mata o processo fantasma (grupo inteiro, no Unix). Usado pelo handler de
/// Ctrl+C e pelo botão de cancelar da interface gráfica.
#[cfg(unix)]
pub(crate) fn kill_child(pid: i32, force: bool) {
    // O filho roda no próprio grupo de processos (process_group(0)), então
    // matamos o grupo inteiro com sinal negativo — sem atingir o NullLock.
    unsafe {
        let sig = if force { libc::SIGKILL } else { libc::SIGTERM };
        libc::kill(-pid, sig);
    }
}

#[cfg(windows)]
pub(crate) fn kill_child(pid: i32, _force: bool) {
    let _ = std::process::Command::new("taskkill")
        .args(["/PID", &pid.to_string(), "/T", "/F"])
        .spawn();
}

/// Trava as páginas de memória do processo na RAM (Linux) — best-effort.
///
/// Impede que o kernel envie páginas contendo chaves/plaintext para o swap,
/// reduzindo cópias de segredos fora da RAM (proteção contra leitura de swap
/// e análise forense de disco). `MCL_ONFAULT` torna o lock incremental e
/// **não fatal**: se uma página futura não puder ser travada, ela continua
/// utilizável (apenas sem lock). Nos demais sistemas, é um no-op.
pub fn harden_memory() -> bool {
    #[cfg(target_os = "linux")]
    {
        let ok = unsafe {
            libc::mlockall(libc::MCL_CURRENT | libc::MCL_FUTURE | libc::MCL_ONFAULT)
        } == 0;
        MEMORY_LOCKED.store(ok, Ordering::SeqCst);
        ok
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = ();
        false
    }
}

/// Zera (sobrescreve com aleatórios + zeros) e remove todos os arquivos nos
/// diretórios temporários registrados. Chamado em situações de cancelamento.
pub fn cleanup_temp_dirs() {
    let dirs: Vec<PathBuf> = TEMP_DIRS.lock().unwrap().drain(..).collect();
    for dir in dirs {
        if let Ok(rd) = std::fs::read_dir(&dir) {
            for entry in rd.flatten() {
                let _ = crate::secure::shred_and_remove(&entry.path());
            }
        }
        let _ = std::fs::remove_dir(&dir);
    }
}
