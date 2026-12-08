//! I/O seguro de disco: leitura/escrita com progresso e sobrescrita
//! destrutiva (shred) de arquivos antes da remoção.

use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;

use anyhow::{bail, Context, Result};

use crate::crypto::random_bytes;
use crate::ui;

/// Tamanho dos chunks de I/O.
const CHUNK: usize = 1 << 20;

/// Lê o arquivo inteiro para a memória mostrando progresso.
pub fn read_file_with_progress(path: &Path) -> Result<Vec<u8>> {
    let file = File::open(path)
        .with_context(|| format!("não foi possível abrir '{}'", path.display()))?;
    let len = file
        .metadata()
        .map(|m| m.len())
        .unwrap_or(0);
    let mut file = file;
    let mut out = Vec::with_capacity(len as usize);
    let mut bar = ui::Progress::new(&format!("lendo {}", ui::purple(&path.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default())), len);
    let mut buf = vec![0u8; CHUNK];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        out.extend_from_slice(&buf[..n]);
        bar.add(n as u64);
    }
    bar.finish(&format!("lido {} bytes", out.len()));
    Ok(out)
}

/// Escreve bytes em um arquivo de forma ATÔMICA, mostrando progresso.
///
/// Resiliência contra queda de energia / crash: os bytes são gravados num
/// arquivo temporário **no mesmo diretório** (rename atômico exige o mesmo
/// filesystem), com `fsync` do arquivo e do diretório-pai antes/depois do
/// `rename`. Assim o destino final é substituído de uma só vez — nunca fica
/// meio-escrito (um cofre corrompido por queda de energia vira impossível).
///
/// `overwrite = false` recusa sobrescrever um arquivo existente (criação
/// segura de cofres); `overwrite = true` substitui o destino (restauração
/// com `--force`).
pub fn write_file_with_progress(path: &Path, data: &[u8], overwrite: bool) -> Result<()> {
    if !overwrite && path.exists() {
        bail!("'{}' já existe", path.display());
    }
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let name = path
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    let tmp = parent.join(format!(".{name}.nullock-{}.tmp", random_suffix()));

    // RAII: remove o temporário se algo falhar antes do rename.
    struct TmpGuard {
        path: std::path::PathBuf,
        committed: bool,
    }
    impl Drop for TmpGuard {
        fn drop(&mut self) {
            if !self.committed {
                let _ = fs::remove_file(&self.path);
            }
        }
    }
    let mut guard = TmpGuard {
        path: tmp.clone(),
        committed: false,
    };

    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&tmp)
        .with_context(|| format!("não foi possível criar '{}'", tmp.display()))?;
    let mut bar = ui::Progress::new(&format!("gravando {}", ui::purple(&name)), data.len() as u64);
    let mut written = 0usize;
    while written < data.len() {
        let n = data.len().min(written + CHUNK);
        file.write_all(&data[written..n])?;
        bar.add((n - written) as u64);
        written = n;
    }
    file.sync_all()?;
    drop(file);

    // Rename atômico: no Unix substitui o destino; no Windows, remove o
    // destino antes quando `overwrite` (o std::fs::rename não substitui lá).
    match fs::rename(&tmp, path) {
        Ok(()) => {}
        Err(_e) if overwrite && path.exists() => {
            fs::remove_file(path)
                .with_context(|| format!("não foi possível substituir '{}'", path.display()))?;
            fs::rename(&tmp, path)
                .with_context(|| format!("não foi possível renomear para '{}'", path.display()))?;
        }
        Err(e) => return Err(e).with_context(|| format!("falha ao gravar '{}'", path.display())),
    }
    guard.committed = true;

    // Durabilidade do próprio rename (sobrevive a queda de energia).
    #[cfg(unix)]
    {
        if let Ok(d) = File::open(parent) {
            let _ = d.sync_all();
        }
    }
    bar.finish(&format!("gravado {} bytes", data.len()));
    Ok(())
}

/// Sufixo aleatório para nomes de arquivo temporário (hex, 8 bytes).
fn random_suffix() -> String {
    let b = random_bytes(8);
    let mut s = String::with_capacity(16);
    for x in b {
        s.push_str(&format!("{x:02x}"));
    }
    s
}

/// Sobrescreve o arquivo com dados aleatórios e depois com zeros, faz sync e
/// o remove. Usado para destruir o original ao trancar um arquivo.
///
/// Nota: em SSDs modernos o controlador pode reordenar/descarta sobrescritas;
/// o shred in-place é uma defesa razoável, não uma garantia absoluta.
pub fn shred_and_remove(path: &Path) -> Result<()> {
    let meta = match fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(_) => {
            // Arquivo não existe mais; nada a fazer.
            return Ok(());
        }
    };
    // Symlink: remove só o link — NUNCA segue o alvo (que pode estar fora
    // da pasta trancada). Seguir destruiria dados alheios ao cofre.
    if meta.is_symlink() {
        fs::remove_file(path)?;
        return Ok(());
    }
    if !meta.is_file() {
        // FIFO, socket, dispositivo…: não há bytes a sobrescrever — remove.
        let _ = fs::remove_file(path);
        return Ok(());
    }
    let len = meta.len();
    let mut file = match OpenOptions::new().write(true).open(path) {
        Ok(f) => f,
        Err(_) => {
            // Sem permissão de escrita: remove direto.
            let _ = fs::remove_file(path);
            return Ok(());
        }
    };

    let mut pos: u64 = 0;
    // Passada 1: bytes aleatórios.
    while pos < len {
        let n = ((len - pos) as usize).min(CHUNK);
        let junk = random_bytes(n);
        file.write_all(&junk)?;
        pos += n as u64;
    }
    file.sync_all().ok();

    // Passada 2: zeros.
    file.seek(SeekFrom::Start(0))?;
    let zeros = vec![0u8; CHUNK];
    pos = 0;
    while pos < len {
        let n = ((len - pos) as usize).min(CHUNK);
        file.write_all(&zeros[..n])?;
        pos += n as u64;
    }
    file.sync_all().ok();
    drop(file);

    fs::remove_file(path)
        .with_context(|| format!("falha ao remover '{}'", path.display()))?;
    Ok(())
}

/// Sobrescreve e remove um arquivo **ou uma árvore de diretórios** inteira.
/// Usado ao trancar pastas (`lock-dir`): zera cada arquivo e remove o resto.
pub fn shred_and_remove_tree(path: &Path) -> Result<()> {
    let meta = match fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(_) => return Ok(()),
    };
    // Symlink: remove só o link, sem tocar no alvo — evita destruir dados
    // fora da pasta trancada e o ENOTDIR do rmdir sobre o link.
    if meta.is_symlink() {
        fs::remove_file(path)?;
        return Ok(());
    }
    if meta.is_dir() {
        let rd = fs::read_dir(path)?;
        for entry in rd.flatten() {
            shred_and_remove_tree(&entry.path())?;
        }
        fs::remove_dir(path)?;
        Ok(())
    } else {
        shred_and_remove(path)
    }
}

/// Destrói apenas o cabeçalho + os primeiros KiBs de um cofre (usado pelo
/// modo pânico): sobrescreve com aleatórios e sincroniza. Rápido o bastante
/// para "milissegundos" mesmo com muitos arquivos.
pub fn shred_header(path: &Path, kill_bytes: u64) -> Result<u64> {
    let meta = match fs::metadata(path) {
        Ok(m) => m,
        Err(_) => return Ok(0),
    };
    if !meta.is_file() {
        return Ok(0);
    }
    let len = meta.len();
    let n = kill_bytes.min(len);
    let mut file = OpenOptions::new()
        .write(true)
        .open(path)
        .with_context(|| format!("não foi possível abrir '{}' para destruição", path.display()))?;
    let junk = random_bytes(n as usize);
    file.write_all(&junk)?;
    file.sync_all().ok();
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shred_removes_file() {
        let dir = std::env::temp_dir().join(format!("nullock-secure-file-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let f = dir.join("alvo.txt");
        fs::write(&f, b"dados sensiveis que serao destruidos").unwrap();

        shred_and_remove(&f).unwrap();
        assert!(!f.exists());

        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn shred_header_kills_magic() {
        let dir = std::env::temp_dir().join(format!("nullock-secure-hdr-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let f = dir.join("vault.nullock");
        fs::write(&f, b"NULLOCKx").unwrap();

        let n = shred_header(&f, 8).unwrap();
        assert_eq!(n, 8);

        let bytes = fs::read(&f).unwrap();
        assert_ne!(&bytes[..7], b"NULLOCK");

        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn atomic_write_creates_replaces_and_leaves_no_tmp() {
        let dir = std::env::temp_dir().join(format!("nullock-secure-atomic-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let f = dir.join("vault.nullock");

        // criação (overwrite=false)
        write_file_with_progress(&f, b"primeiro", false).unwrap();
        assert_eq!(fs::read(&f).unwrap(), b"primeiro");
        // recusa sobrescrever sem --force
        assert!(write_file_with_progress(&f, b"segundo", false).is_err());
        // substituição atômica (overwrite=true)
        write_file_with_progress(&f, b"segundo", true).unwrap();
        assert_eq!(fs::read(&f).unwrap(), b"segundo");

        // nenhum arquivo temporário órfão
        let leftovers: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .filter(|e| e.path().to_string_lossy().contains(".tmp"))
            .collect();
        assert!(leftovers.is_empty(), "sobraram temporários: {leftovers:?}");

        fs::remove_dir_all(&dir).ok();
    }

    #[cfg(unix)]
    #[test]
    fn shred_tree_keeps_symlink_targets() {
        // Regressão: trancar uma pasta com symlinks não pode seguir os links
        // e destruir os alvos (que podem estar fora da pasta) nem falhar com
        // ENOTDIR no rmdir do link.
        use std::os::unix::fs::symlink;
        let dir = std::env::temp_dir().join(format!("nullock-secure-links-{}", std::process::id()));
        let pasta = dir.join("pasta");
        fs::create_dir_all(&pasta).unwrap();
        fs::write(pasta.join("real.txt"), b"dentro").unwrap();

        // Alvos FORA da pasta: não podem ser tocados.
        fs::write(dir.join("alvo_file.txt"), b"dados fora").unwrap();
        fs::create_dir_all(dir.join("alvo_pasta")).unwrap();
        fs::write(dir.join("alvo_pasta").join("x.txt"), b"x").unwrap();

        symlink(dir.join("alvo_file.txt"), pasta.join("link_file")).unwrap();
        symlink(dir.join("alvo_pasta"), pasta.join("link_pasta")).unwrap();
        symlink("real.txt", pasta.join("link_relativo")).unwrap();

        shred_and_remove_tree(&pasta).unwrap();
        assert!(!pasta.exists());

        // Alvos externos intactos.
        assert_eq!(fs::read_to_string(dir.join("alvo_file.txt")).unwrap(), "dados fora");
        assert_eq!(fs::read_to_string(dir.join("alvo_pasta").join("x.txt")).unwrap(), "x");

        fs::remove_dir_all(&dir).ok();
    }

    #[cfg(unix)]
    #[test]
    fn shred_symlink_removes_only_the_link() {
        use std::os::unix::fs::symlink;
        let dir = std::env::temp_dir().join(format!("nullock-secure-slink-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("alvo.txt"), b"intacto").unwrap();
        symlink(dir.join("alvo.txt"), dir.join("link")).unwrap();

        shred_and_remove(&dir.join("link")).unwrap();
        assert!(!dir.join("link").exists());
        assert_eq!(fs::read_to_string(dir.join("alvo.txt")).unwrap(), "intacto");

        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn shred_removes_tree() {
        let dir = std::env::temp_dir().join(format!("nullock-secure-tree-{}", std::process::id()));
        fs::create_dir_all(dir.join("sub")).unwrap();
        fs::write(dir.join("a.txt"), b"aaa").unwrap();
        fs::write(dir.join("sub").join("b.txt"), b"bbb").unwrap();

        shred_and_remove_tree(&dir).unwrap();
        assert!(!dir.exists());
    }
}
