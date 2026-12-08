//! Modo de leitura segura (`nullock view`) — Q8.
//!
//! Abre um documento confidencial (PDF, TXT, imagem…) num diretório em RAM
//! (`/dev/shm` no Linux) com permissões restritas e, assim que o visualizador
//! é fechado, **sobrescreve e remove** o arquivo temporário (auto-shred) —
//! sem deixar o conteúdo recuperável por ferramentas forenses.
//!
//! Diferente do `unlock` (que restaura o arquivo de forma PERSISTENTE), o
//! `view` é efêmero: o plaintext vive só enquanto você estiver olhando.

use std::fs;
use std::path::Path;
use std::process::Command;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use anyhow::{bail, Context, Result};
use zeroize::Zeroizing;

use crate::{ghost, state, ui, vault};

/// Descriptografa o cofre, abre o conteúdo no visualizador padrão e tritura o
/// temporário assim que o visualizador é fechado.
pub fn view(vault_path: &Path, password: Option<Zeroizing<String>>) -> Result<()> {
    ui::step("descriptografando em memória (modo leitura segura)…");
    let dec = vault::decrypt_vault(vault_path, password)?;
    if dec.header.is_dir() {
        bail!("cofres de pasta não podem ser visualizados; use `nullock unlock`");
    }

    let name = ghost::sanitize_name(if dec.meta.name.is_empty() {
        "documento.bin"
    } else {
        &dec.meta.name
    });
    let (dir, in_ram) = ghost::ghost_dir()?;
    state::TEMP_DIRS.lock().unwrap().push(dir.clone());
    if in_ram {
        ui::ok("abrindo em RAM (tmpfs /dev/shm) — zero rastro no disco");
    } else {
        ui::warn(
            "tmpfs (/dev/shm) indisponível — usando diretório temporário do SO; tudo será zerado ao fechar",
        );
    }

    let file = dir.join(&name);
    fs::write(&file, &dec.content[..])
        .with_context(|| format!("falha ao gravar '{}'", file.display()))?;
    drop(dec.content);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&file, fs::Permissions::from_mode(0o600));
    }

    ui::step(&format!("👁 abrindo '{}'…", file.display()));
    open_viewer(&file)?;

    // Espera o visualizador fechar (detecta via /proc no Linux; Enter nos
    // demais) e então tritura. Ctrl+C também zera tudo (handler global).
    wait_until_closed(&file);

    ui::step("zerando rastro (overwrite + remoção)…");
    ghost::cleanup_dir(&dir);
    ui::ok("visualizador fechado — documento triturado da RAM/disco");
    Ok(())
}

/// Abre o arquivo no visualizador configurado (`NULLOCK_VIEWER`, com suporte a
/// `{file}`) ou no padrão do sistema.
fn open_viewer(file: &Path) -> Result<()> {
    if let Some(v) = std::env::var_os("NULLOCK_VIEWER") {
        let cmdline = v.to_string_lossy().replace("{file}", &file.to_string_lossy());
        let parts: Vec<String> = cmdline.split_whitespace().map(str::to_string).collect();
        if parts.is_empty() {
            bail!("NULLOCK_VIEWER vazio");
        }
        let mut cmd = Command::new(&parts[0]);
        cmd.args(&parts[1..]);
        cmd.spawn()
            .context("falha ao abrir o visualizador (NULLOCK_VIEWER)")?;
        return Ok(());
    }
    #[cfg(target_os = "linux")]
    {
        Command::new("xdg-open")
            .arg(file)
            .spawn()
            .context("falha ao abrir com xdg-open")?;
    }
    #[cfg(target_os = "macos")]
    {
        Command::new("open")
            .arg(file)
            .spawn()
            .context("falha ao abrir com open")?;
    }
    #[cfg(target_os = "windows")]
    {
        Command::new("cmd")
            .arg("/C")
            .arg("start")
            .arg("")
            .arg(file)
            .spawn()
            .context("falha ao abrir com start")?;
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
    {
        bail!("sistema operacional não suportado para `view`");
    }
    Ok(())
}

#[cfg(target_os = "linux")]
fn wait_until_closed(file: &Path) {
    // 1) espera o visualizador abrir o arquivo (até 15s) — evita triturar
    // antes de o viewer ter tido chance de abrir;
    let deadline = Instant::now() + Duration::from_secs(15);
    while Instant::now() < deadline && !is_open(file) {
        if state::CANCELLED.load(Ordering::SeqCst) {
            return;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    // 2) espera fechar: nenhum processo com o arquivo aberto (dupla checagem).
    loop {
        if state::CANCELLED.load(Ordering::SeqCst) {
            return;
        }
        if !is_open(file) {
            std::thread::sleep(Duration::from_millis(400));
            if !is_open(file) {
                return;
            }
        }
        std::thread::sleep(Duration::from_millis(300));
    }
}

/// Verifica se algum processo tem `path` aberto (varre `/proc/*/fd`).
#[cfg(target_os = "linux")]
fn is_open(path: &Path) -> bool {
    let Ok(rd) = fs::read_dir("/proc") else {
        return false;
    };
    for e in rd.flatten() {
        let fd_dir = e.path().join("fd");
        let Ok(fds) = fs::read_dir(&fd_dir) else {
            continue;
        };
        for f in fds.flatten() {
            if fs::read_link(f.path())
                .map(|t| t == path)
                .unwrap_or(false)
            {
                return true;
            }
        }
    }
    false
}

#[cfg(not(target_os = "linux"))]
fn wait_until_closed(_file: &Path) {
    println!();
    ui::step("feche o visualizador e pressione Enter para triturar o documento");
    let mut line = String::new();
    let _ = std::io::stdin().read_line(&mut line);
}
