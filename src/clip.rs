//! Auto-limpador do clipboard (recurso pro da spec): se o cofre contiver
//! texto/chave, `nullock copy` coloca no clipboard e **apaga a área de
//! transferência após 15 segundos** — a chave não fica pendurada.

use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

use anyhow::{bail, Context, Result};
use zeroize::Zeroizing;

use crate::ui;
use crate::vault;

const CLEAR_AFTER_SECS: u64 = 15;

#[allow(dead_code)] // Pbcopy/PowerShell só existem em macOS/Windows
enum ClipTool {
    Xclip,
    Xsel,
    WlCopy,
    Pbcopy,
    PowerShell,
}

impl ClipTool {
    fn write(&self, data: &[u8]) -> Result<()> {
        let mut cmd = match self {
            Self::Xclip => {
                let mut c = Command::new("xclip");
                c.args(["-selection", "clipboard", "-i"]);
                c
            }
            Self::Xsel => {
                let mut c = Command::new("xsel");
                c.args(["-i", "--clipboard"]);
                c
            }
            Self::WlCopy => {
                let mut c = Command::new("wl-copy");
                c.arg("--foreground");
                c
            }
            Self::Pbcopy => Command::new("pbcopy"),
            Self::PowerShell => {
                let mut c = Command::new("powershell");
                c.args(["-NoProfile", "-Command", "Set-Clipboard"]);
                c
            }
        };
        let mut child = cmd
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .with_context(|| "falha ao iniciar a ferramenta de clipboard")?;
        {
            use std::io::Write as _;
            if let Some(mut stdin) = child.stdin.take() {
                stdin.write_all(data)?;
            }
        }
        let status = child.wait()?;
        if !status.success() {
            bail!("a ferramenta de clipboard falhou (status {status})");
        }
        Ok(())
    }
}

/// Copia o conteúdo (texto) de um cofre para o clipboard e agenda a limpeza.
///
/// O plaintext é validado como UTF-8 **sem criar cópias desprotegidas**: o
/// buffer original é `Zeroizing` e é apagado da RAM ao sair de escopo.
pub fn copy(vault_path: &Path, password: Option<Zeroizing<String>>) -> Result<()> {
    let dec = vault::decrypt_vault(vault_path, password)?;
    let content: &[u8] = &dec.content[..];
    match std::str::from_utf8(content) {
        Ok(_) => {}
        Err(_) => {
            bail!(
                "o cofre '{}' não contém texto UTF-8 — `copy` só funciona com texto/chaves",
                dec.meta.name
            )
        }
    }

    let tool = detect_tool()?;
    tool.write(content)?;

    ui::ok(&format!(
        "copiado '{}' para o clipboard — será apagado em {CLEAR_AFTER_SECS} s",
        dec.meta.name
    ));

    // Agenda a limpeza em segundo plano.
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(CLEAR_AFTER_SECS));
        let _ = tool.write(b"");
        ui::ok("clipboard apagado (auto-limpeza de 15 s)");
    });

    Ok(())
}

fn detect_tool() -> Result<ClipTool> {
    #[cfg(target_os = "windows")]
    {
        return Ok(ClipTool::PowerShell);
    }
    #[cfg(target_os = "macos")]
    {
        return Ok(ClipTool::Pbcopy);
    }
    #[cfg(target_os = "linux")]
    {
        for (bin, tool) in [
            ("xclip", ClipTool::Xclip),
            ("xsel", ClipTool::Xsel),
            ("wl-copy", ClipTool::WlCopy),
        ] {
            if Command::new(bin)
                .arg("--version")
                .output()
                .map(|o| o.status.success())
                .unwrap_or(false)
            {
                return Ok(tool);
            }
        }
        bail!("nenhuma ferramenta de clipboard encontrada. Instale xclip, xsel ou wl-clipboard.");
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        bail!("sistema operacional não suportado para clipboard")
    }
}
