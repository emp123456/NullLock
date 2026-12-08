//! Interface gráfica do NullLock — `nullock gui` (ou `nullock` sem
//! argumentos).
//!
//! A UI é web interna: o binário serve uma aplicação Tailwind/React
//! (identidade NullPass) de uma porta local `127.0.0.1` e a janela nativa
//! (desktop/, Electron) a carrega frameless. A versão via navegador do
//! sistema foi removida. Toda a criptografia continua no processo, com as
//! mesmas garantias do CLI (senhas em `Zeroizing`, `mlockall`, zero rastro).

use anyhow::Result;

/// Sobe o servidor local, abre a janela e bloqueia até o processo ser
/// encerrado (Ctrl+C / fechar o processo).
pub fn run() -> Result<()> {
    crate::web::run()
}
