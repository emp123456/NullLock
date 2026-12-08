//! Execução fantasma (Ghost Execution) — o maior diferencial do NullLock.
//!
//! `nullock run cofre.nullock`: o conteúdo é descriptografado em memória,
//! gravado numa pasta isolada em RAM (tmpfs `/dev/shm` no Linux) com
//! permissões restritas, executado, e **todos os bytes são sobrescritos e
//! o diretório removido** assim que o processo encerra — zero rastro no disco.
//!
//! No Windows (sem tmpfs) usamos o diretório temporário do sistema e
//! zeramos/removemos tudo após a execução, com aviso ao usuário.

use std::ffi::OsString;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};

use anyhow::{bail, Context, Result};
use zeroize::Zeroizing;

use crate::crypto;
use crate::state;
use crate::ui;
use crate::vault;

/// Callback de linha capturada (stdout/stderr do processo fantasma),
/// usado pela interface gráfica para exibir a saída ao vivo.
pub type LineCallback = Box<dyn FnMut(&str) + Send>;

/// Executa o cofre em modo fantasma e retorna o código de saída.
///
/// Se `on_line` for fornecido (interface gráfica), stdout/stderr do processo
/// são capturados e cada linha completa é entregue ao callback em tempo real
/// (as linhas chegam de duas threads, por isso o Mutex). Sem callback, a
/// saída é herdada do terminal, como no CLI.
pub fn run(
    vault_path: &Path,
    args: &[OsString],
    password: Option<Zeroizing<String>>,
    on_line: Option<LineCallback>,
) -> Result<i32> {
    ui::step("descriptografando em memória…");
    let dec = vault::decrypt_vault(vault_path, password)?;
    if dec.header.is_dir() {
        bail!("cofres de pasta não podem ser executados; use `nullock unlock`");
    }

    let name = sanitize_name(if dec.meta.name.is_empty() { "payload.bin" } else { &dec.meta.name });

    let (dir, in_ram) = ghost_dir()?;
    state::TEMP_DIRS.lock().unwrap().push(dir.clone());
    if in_ram {
        ui::ok("executando em RAM (tmpfs /dev/shm) — zero rastro no disco");
    } else {
        ui::warn("tmpfs (/dev/shm) indisponível — usando diretório temporário do SO; tudo será zerado ao encerrar");
    }

    let bin = dir.join(&name);
    // O plaintext vive num buffer Zeroizing; a gravação só o observa.
    fs::write(&bin, &dec.content[..])
        .with_context(|| format!("falha ao gravar '{}' na RAM", bin.display()))?;
    drop(dec.content);

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = if dec.meta.mode & 0o111 != 0 {
            dec.meta.mode & 0o7777
        } else {
            dec.meta.mode | 0o755
        };
        fs::set_permissions(&bin, fs::Permissions::from_mode(mode))?;
    }

    ui::step(&format!("👻 iniciando '{}'…", bin.display()));

    let capture = on_line.is_some();
    let mut cmd = Command::new(&bin);
    cmd.args(args);
    if capture {
        cmd.stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
    } else {
        cmd.stdin(Stdio::inherit())
            .stdout(Stdio::inherit())
            .stderr(Stdio::inherit());
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // Grupo próprio: Ctrl+C mata só o fantasma, nunca o NullLock.
        cmd.process_group(0);
    }

    let mut child = cmd
        .spawn()
        .with_context(|| format!("falha ao executar '{}'", bin.display()))?;
    let pid = child.id() as i32;
    state::CHILD_PID.store(pid, Ordering::SeqCst);

    // Captura: duas threads leem stdout e stderr em paralelo (evita deadlock
    // por pipe cheio) e entregam as linhas ao callback compartilhado.
    let status = if capture {
        let stdout = child.stdout.take().expect("stdout capturado");
        let stderr = child.stderr.take().expect("stderr capturado");
        let cb = on_line.expect("callback presente na captura");
        let cb = Arc::new(Mutex::new(cb));
        let r1 = std::thread::spawn({
            let cb = Arc::clone(&cb);
            move || pump_lines(stdout, cb)
        });
        let r2 = std::thread::spawn(move || pump_lines(stderr, cb));
        let st = child.wait().context("falha ao aguardar o processo fantasma")?;
        let _ = r1.join();
        let _ = r2.join();
        st
    } else {
        child
            .wait()
            .context("falha ao aguardar o processo fantasma")?
    };
    state::CHILD_PID.store(0, Ordering::SeqCst);

    // ── Limpeza: sobrescreve o binário com aleatórios/zeros e remove tudo ──
    ui::step("zerando rastro (overwrite + remoção)…");
    cleanup_dir(&dir);

    let cancelled = state::CANCELLED.load(Ordering::SeqCst);
    match status.code() {
        Some(code) => {
            if cancelled {
                ui::warn("execução interrompida pelo usuário (Ctrl+C)");
                Ok(130)
            } else {
                Ok(code)
            }
        }
        None => {
            ui::warn("processo fantasma terminou por sinal");
            Ok(130)
        }
    }
}

/// Lê um stream (stdout/stderr) até EOF, monta linhas completas e as entrega
/// ao callback. Executado numa thread própria por stream.
fn pump_lines<R: std::io::Read + Send + 'static>(mut reader: R, cb: Arc<Mutex<LineCallback>>) {
    let mut buf = String::new();
    let mut chunk = [0u8; 4096];
    loop {
        match reader.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                buf.push_str(&String::from_utf8_lossy(&chunk[..n]));
                while let Some(pos) = buf.find('\n') {
                    let line: String = buf.drain(..=pos).collect();
                    let mut cb = cb.lock().expect("callback do ghost");
                    cb(line.trim_end_matches(['\r', '\n']));
                }
            }
            Err(_) => break,
        }
    }
    if !buf.is_empty() {
        let mut cb = cb.lock().expect("callback do ghost");
        cb(buf.trim_end());
    }
}

/// Zera todos os arquivos do diretório temporário e o remove.
pub fn cleanup_dir(dir: &Path) {
    if let Ok(rd) = fs::read_dir(dir) {
        for entry in rd.flatten() {
            let _ = crate::secure::shred_and_remove(&entry.path());
        }
    }
    let _ = fs::remove_dir(dir);
    state::TEMP_DIRS
        .lock()
        .unwrap()
        .retain(|d| d != dir);
}

/// Escolhe o diretório temporário: `/dev/shm` (RAM) no Linux quando possível;
/// caso contrário, o diretório temporário do SO.
pub(crate) fn ghost_dir() -> Result<(PathBuf, bool)> {
    #[cfg(any(target_os = "linux", target_os = "android"))]
    {
        let shm = Path::new("/dev/shm");
        if shm.is_dir() {
            for _ in 0..8 {
                let d = shm.join(format!("nullock-{}", random_hex(8)));
                match fs::create_dir(&d) {
                    Ok(()) => {
                        #[cfg(unix)]
                        {
                            use std::os::unix::fs::PermissionsExt;
                            let _ = fs::set_permissions(&d, fs::Permissions::from_mode(0o700));
                        }
                        return Ok((d, true));
                    }
                    Err(_) => continue,
                }
            }
        }
    }

    let base = std::env::temp_dir();
    let d = base.join(format!("nullock-{}", random_hex(8)));
    fs::create_dir(&d)
        .with_context(|| format!("falha ao criar diretório temporário em '{}'", base.display()))?;
    Ok((d, false))
}

pub(crate) fn sanitize_name(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    for c in name.chars() {
        if c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_' {
            out.push(c);
        } else {
            out.push('_');
        }
    }
    if out.is_empty() {
        out.push_str("payload.bin");
    }
    out
}

fn random_hex(bytes: usize) -> String {
    let b = crypto::random_bytes(bytes);
    let mut s = String::with_capacity(bytes * 2);
    for x in b {
        let _ = write!(s, "{x:02x}");
    }
    s
}
