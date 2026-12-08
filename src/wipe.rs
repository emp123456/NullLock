//! Modo de sanitização de emergência (Panic Wipe).
//!
//! `nullock panic-set` grava um hash Argon2id da senha de pânico em
//! `~/.config/nullock/panic.key`. `nullock wipe` exige essa senha e, se
//! correta, destrói o cabeçalho de todos os cofres `.nullock` do diretório
//! (sobrescrevendo com bytes aleatórios) — tornando a recuperação
//! matematicamente impossível em milissegundos.

use std::fmt::Write as _;
use std::fs::{self, OpenOptions};
use std::io::Write as _;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use zeroize::Zeroizing;

use crate::crypto;
use crate::secure;
use crate::ui;
use crate::vault;

/// Parâmetros do Argon2id para a senha de pânico (leves: roda a cada `wipe`).
const PANIC_MEM_KIB: u32 = 16_384;
const PANIC_ITERATIONS: u32 = 2;
const PANIC_PARALLELISM: u32 = 4;

const CONFIG_MAGIC: &str = "NULLOCK_PANIC_V1";

struct PanicKeyFile {
    salt: [u8; crypto::SALT_LEN],
    mem_kib: u32,
    iterations: u32,
    parallelism: u32,
    hash: Vec<u8>,
}

/// Configura (ou reconfigura) a senha de pânico (prompt do terminal).
pub fn panic_set() -> Result<()> {
    let pw = ui::prompt_password_twice("senha de pânico")?;
    panic_set_with_password(pw)
}

/// Configura a senha de pânico com uma senha já fornecida (interface gráfica).
pub fn panic_set_with_password(pw: Zeroizing<String>) -> Result<()> {
    let salt: [u8; crypto::SALT_LEN] =
        crypto::random_bytes(crypto::SALT_LEN).try_into().unwrap();
    let hash = crypto::derive_key(
        pw.as_bytes(),
        &salt,
        PANIC_MEM_KIB,
        PANIC_ITERATIONS,
        PANIC_PARALLELISM,
    )?;

    let mut out = String::new();
    out.push_str(CONFIG_MAGIC);
    out.push('\n');
    out.push_str(&to_hex(&salt));
    out.push('\n');
    out.push_str(&PANIC_MEM_KIB.to_string());
    out.push('\n');
    out.push_str(&PANIC_ITERATIONS.to_string());
    out.push('\n');
    out.push_str(&PANIC_PARALLELISM.to_string());
    out.push('\n');
    out.push_str(&to_hex(&hash));
    out.push('\n');

    let path = panic_key_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("falha ao criar '{}'", parent.display()))?;
    }
    let mut opts = OpenOptions::new();
    opts.write(true);
    #[cfg(unix)]
    {
        // Não segue symlink pré-existente no caminho da chave de pânico.
        use std::os::unix::fs::OpenOptionsExt;
        opts.custom_flags(libc::O_NOFOLLOW);
    }
    let mut file = opts
        .create_new(true)
        .open(&path)
        .or_else(|_| {
            // Já existe (arquivo normal): sobrescreve.
            OpenOptions::new().write(true).truncate(true).open(&path)
        })
        .with_context(|| format!("falha ao gravar '{}'", path.display()))?;
    file.write_all(out.as_bytes())?;
    file.sync_all()?;
    drop(file);
    set_private_perm(&path)?;

    ui::ok(&format!(
        "senha de pânico configurada em {}",
        path.display()
    ));
    ui::warn("guarde esta senha com cuidado: `nullock wipe` com ela é irreversível");
    Ok(())
}

/// Modo pânico: destrói os cabeçalhos de todos os cofres `.nullock`.
/// (Prompt de senha do terminal.)
pub fn wipe(recursive: bool, delete: bool, dir: Option<&Path>) -> Result<()> {
    let pw = ui::prompt_password("senha de pânico")?;
    wipe_with_password(recursive, delete, dir, pw)
}

/// Modo pânico com senha já fornecida (interface gráfica).
pub fn wipe_with_password(
    recursive: bool,
    delete: bool,
    dir: Option<&Path>,
    pw: Zeroizing<String>,
) -> Result<()> {
    let path = panic_key_path();
    if !path.exists() {
        bail!(
            "nenhuma senha de pânico configurada. Rode `nullock panic-set` primeiro."
        );
    }
    let stored = read_panic_key(&path)?;
    let ok = crypto::verify_password(
        pw.as_bytes(),
        &stored.salt,
        stored.mem_kib,
        stored.iterations,
        stored.parallelism,
        &stored.hash,
    )?;
    drop(pw);
    if !ok {
        bail!("senha de pânico incorreta — operação abortada");
    }

    let scan_dir = dir.unwrap_or(Path::new("."));
    let vaults = find_vaults(scan_dir, recursive)?;
    if vaults.is_empty() {
        ui::warn("nenhum cofre .nullock encontrado — nada a destruir");
        return Ok(());
    }

    ui::step(&format!(
        "🧹 destruindo cabeçalhos de {} cofre(s)…",
        vaults.len()
    ));
    for v in &vaults {
        secure::shred_header(v, 4096)?;
        if delete {
            let _ = fs::remove_file(v);
        }
    }
    ui::ok(&format!(
        "{} cabeçalho(s) destruído(s) — recuperação impossível",
        vaults.len()
    ));
    Ok(())
}

fn find_vaults(dir: &Path, recursive: bool) -> Result<Vec<PathBuf>> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let rd = match fs::read_dir(&d) {
            Ok(r) => r,
            Err(_) => continue,
        };
        for entry in rd.flatten() {
            let p = entry.path();
            // symlink_metadata: symlinks não são seguidos (nem ciclos nem
            // destruição do alvo através do link).
            let m = match fs::symlink_metadata(&p) {
                Ok(m) => m,
                Err(_) => continue,
            };
            if m.file_type().is_symlink() {
                continue;
            }
            if m.is_dir() {
                if recursive {
                    stack.push(p);
                }
            } else if p.extension().map(|e| e == vault::VAULT_EXT).unwrap_or(false) {
                out.push(p);
            }
        }
    }
    out.sort();
    Ok(out)
}

fn read_panic_key(path: &Path) -> Result<PanicKeyFile> {
    let raw = fs::read_to_string(path)
        .with_context(|| format!("falha ao ler '{}'", path.display()))?;
    let mut lines = raw.lines();
    if lines.next() != Some(CONFIG_MAGIC) {
        bail!("arquivo de senha de pânico inválido");
    }
    let salt = from_hex(lines.next().context("arquivo de pânico corrompido")?)?;
    let mem_kib: u32 = lines.next().context("corrompido")?.parse()?;
    let iterations: u32 = lines.next().context("corrompido")?.parse()?;
    let parallelism: u32 = lines.next().context("corrompido")?.parse()?;
    let hash = from_hex(lines.next().context("corrompido")?)?;
    if salt.len() != crypto::SALT_LEN {
        bail!("salt de pânico inválido");
    }
    let mut s = [0u8; crypto::SALT_LEN];
    s.copy_from_slice(&salt);
    Ok(PanicKeyFile {
        salt: s,
        mem_kib,
        iterations,
        parallelism,
        hash,
    })
}

fn panic_key_path() -> PathBuf {
    if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME") {
        return PathBuf::from(xdg).join("nullock").join("panic.key");
    }
    if let Some(home) = std::env::var_os("HOME") {
        return PathBuf::from(home).join(".config").join("nullock").join("panic.key");
    }
    std::env::temp_dir().join("nullock-panic.key")
}

/// True se uma senha de pânico já foi configurada (interface web).
pub fn panic_key_exists() -> bool {
    panic_key_path().exists()
}

#[cfg(unix)]
fn set_private_perm(path: &Path) -> Result<()> {
    fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
    Ok(())
}

fn to_hex(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        let _ = write!(s, "{b:02x}");
    }
    s
}

fn from_hex(s: &str) -> Result<Vec<u8>> {
    if !s.len().is_multiple_of(2) {
        bail!("hex inválido");
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).map_err(|_| anyhow::anyhow!("hex inválido")))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panic_key_roundtrip() {
        let pw = zeroize::Zeroizing::new("senha-panico".to_string());
        let salt: [u8; crypto::SALT_LEN] =
            crypto::random_bytes(crypto::SALT_LEN).try_into().unwrap();
        let hash = crypto::derive_key(
            pw.as_bytes(),
            &salt,
            PANIC_MEM_KIB,
            PANIC_ITERATIONS,
            PANIC_PARALLELISM,
        )
        .unwrap();

        let mut text = String::new();
        text.push_str(CONFIG_MAGIC);
        text.push('\n');
        text.push_str(&to_hex(&salt));
        text.push('\n');
        text.push_str(&PANIC_MEM_KIB.to_string());
        text.push('\n');
        text.push_str(&PANIC_ITERATIONS.to_string());
        text.push('\n');
        text.push_str(&PANIC_PARALLELISM.to_string());
        text.push('\n');
        text.push_str(&to_hex(&hash));
        text.push('\n');

        let dir = std::env::temp_dir().join(format!("nullock-panic-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("panic.key");
        fs::write(&path, text).unwrap();

        let stored = read_panic_key(&path).unwrap();
        assert_eq!(stored.salt, salt);
        let ok = crypto::verify_password(
            pw.as_bytes(),
            &stored.salt,
            stored.mem_kib,
            stored.iterations,
            stored.parallelism,
            &stored.hash,
        )
        .unwrap();
        assert!(ok);
        let bad = crypto::verify_password(
            b"outra-senha",
            &stored.salt,
            stored.mem_kib,
            stored.iterations,
            stored.parallelism,
            &stored.hash,
        )
        .unwrap();
        assert!(!bad);

        fs::remove_dir_all(&dir).ok();
    }
}
