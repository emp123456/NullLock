//! Operações centrais do cofre: trancar, destrancar, arquivar pastas,
//! inspecionar e listar.

use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use zeroize::Zeroizing;

use crate::crypto::{self, Cipher};
use crate::format::{self, Header, COMPRESS_ZSTD, FLAG_HAS_PADDING, FLAG_IS_DIR};
use crate::payload::{self, PayloadMeta};
use crate::secure;
use crate::ui;

/// Extensão dos cofres NullLock.
pub const VAULT_EXT: &str = "nullock";

#[derive(Clone)]
pub struct LockOptions {
    pub keep_original: bool,
    pub no_compress: bool,
    pub cipher: Cipher,
    pub mem_kib: u32,
    pub iterations: u32,
    pub parallelism: u32,
    pub password: Option<Zeroizing<String>>,
}

impl Default for LockOptions {
    fn default() -> Self {
        Self {
            keep_original: false,
            no_compress: false,
            cipher: Cipher::Aes256Gcm,
            mem_kib: crypto::DEFAULT_MEM_KIB,
            iterations: crypto::DEFAULT_ITERATIONS,
            parallelism: crypto::DEFAULT_PARALLELISM,
            password: None,
        }
    }
}

// ---------------------------------------------------------------------------
// Lock (arquivo único)
// ---------------------------------------------------------------------------

/// Tranca um arquivo: comprime, cifra e substitui o original pelo cofre
/// `.nullock` (o original é sobrescrito com aleatórios antes de ser removido).
pub fn lock_file(path: &Path, opts: &LockOptions) -> Result<PathBuf> {
    let meta = fs::metadata(path)
        .with_context(|| format!("não foi possível acessar '{}'", path.display()))?;
    if !meta.is_file() {
        bail!("'{}' não é um arquivo", path.display());
    }
    let name = file_stem_name(path);
    let mode = mode_of(&meta);

    let content = secure::read_file_with_progress(path)?;
    let vault = build_vault(&name, mode, false, &content, opts)?;
    drop(content);
    ui::step("substituindo original pelo cofre…");

    let out_path = vault_path_for(path);
    // Se o cofre já existir (arquivo destrancado antes e não re-trancado),
    // sobrescreve — é o mesmo bloco lógico sendo recifrado.
    secure::write_file_with_progress(&out_path, &vault, true)?;
    drop(vault);

    if !opts.keep_original {
        secure::shred_and_remove(path)?;
    }
    // Avisa o NullGuard (aprovação silenciosa do ecossistema): o original
    // sumiu e o cofre novo apareceu — mudança legítima, não alerta.
    crate::peer::notify_nullguard(&[&out_path, path]);
    Ok(out_path)
}

/// Tranca uma pasta inteira: empacota em tar (em memória), comprime, cifra.
pub fn lock_dir(path: &Path, opts: &LockOptions) -> Result<PathBuf> {
    let meta = fs::metadata(path)
        .with_context(|| format!("não foi possível acessar '{}'", path.display()))?;
    if !meta.is_dir() {
        bail!("'{}' não é uma pasta", path.display());
    }
    let base = path
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "pasta".to_string());
    let mode = mode_of(&meta);

    ui::step("empacotando pasta (tar)…");
    let tar_bytes = build_tar(path, &base)?;
    ui::ok(&format!(
        "pasta empacotada: {} bytes",
        tar_bytes.len()
    ));

    let vault = build_vault(&base, mode, true, &tar_bytes, opts)?;
    drop(tar_bytes);

    let out_path = path.with_file_name(format!("{base}.{VAULT_EXT}"));
    // Sobrescreve um cofre homônimo já existente (re-trancar após destrancar).
    secure::write_file_with_progress(&out_path, &vault, true)?;
    drop(vault);

    if !opts.keep_original {
        secure::shred_and_remove_tree(path)?;
    }
    crate::peer::notify_nullguard(&[&out_path, path]);
    Ok(out_path)
}

/// Constrói o contêiner `.nullock` completo em memória.
fn build_vault(
    name: &str,
    mode: u32,
    is_dir: bool,
    content: &[u8],
    opts: &LockOptions,
) -> Result<Vec<u8>> {
    let password = match &opts.password {
        Some(p) => p.clone(),
        None => ui::prompt_password_twice("senha do cofre")?,
    };

    let raw = payload::build_payload(name, mode, content.len() as u64, content)?;
    let raw = payload::wrap_raw(&raw)?;

    let compress_id = if opts.no_compress {
        format::COMPRESS_NONE
    } else {
        COMPRESS_ZSTD
    };
    let compressed = payload::compress(&raw, compress_id)?;
    drop(raw);

    let salt: [u8; crypto::SALT_LEN] = crypto::random_bytes(crypto::SALT_LEN).try_into().unwrap();
    let nonce: [u8; crypto::NONCE_LEN] =
        crypto::random_bytes(crypto::NONCE_LEN).try_into().unwrap();

    ui::step(&format!(
        "derivando chave (Argon2id, {} MiB, {} iterações)…",
        opts.mem_kib / 1024,
        opts.iterations
    ));
    let key = crypto::derive_key(
        password.as_bytes(),
        &salt,
        opts.mem_kib,
        opts.iterations,
        opts.parallelism,
    )?;

    // Padding aleatório: oculta o tamanho real dos dados.
    let plain_len = format::padded_len(compressed.len() as u64);
    let mut plain = Zeroizing::new(Vec::with_capacity(plain_len as usize));
    plain.extend_from_slice(&compressed);
    drop(compressed);
    let pad = (plain_len as usize) - plain.len();
    plain.extend_from_slice(&crypto::random_bytes(pad));

    ui::step(&format!("cifrando com {}…", opts.cipher.name()));
    let ct = crypto::seal(opts.cipher, &key, &nonce, &plain)?;
    drop(plain);
    drop(key);

    let mut flags = FLAG_HAS_PADDING;
    if is_dir {
        flags |= FLAG_IS_DIR;
    }
    let header = Header {
        salt,
        mem_kib: opts.mem_kib,
        iterations: opts.iterations,
        parallelism: opts.parallelism as u8,
        cipher_id: opts.cipher.id(),
        compress_id,
        flags,
        nonce,
        ct_len: ct.len() as u64,
        payload_len: plain_len - pad as u64,
    };

    let mut out = Vec::with_capacity(format::HEADER_LEN + ct.len());
    out.extend_from_slice(&header.serialize());
    out.extend_from_slice(&ct);
    drop(ct);
    Ok(out)
}

// ---------------------------------------------------------------------------
// Unlock
// ---------------------------------------------------------------------------

pub struct UnlockResult {
    pub out_path: PathBuf,
    /// `true` para cofres de pasta (o original restaurado é um diretório).
    pub is_dir: bool,
}

/// Destranca um cofre e restaura o arquivo/pasta original no destino.
pub fn unlock(
    vault_path: &Path,
    dest: Option<&Path>,
    force: bool,
    password: Option<Zeroizing<String>>,
) -> Result<UnlockResult> {
    let dec = decrypt_vault(vault_path, password)?;

    // Semântica do destino:
    //  - cofre de PASTA: o destino é o diretório-pai; a pasta-base do tar é
    //    recriada dentro dele (nunca aninhada duas vezes).
    //  - cofre de ARQUIVO: destino é o caminho do arquivo restaurado; se for
    //    um diretório existente (ou terminar em "/"), o arquivo entra nele.
    // Sem destino explícito, o padrão é o diretório do próprio cofre: o
    // original volta exatamente para onde estava quando foi trancado — e
    // nunca para o cwd do processo (que, na GUI, é o diretório de lançamento
    // da janela, não a pasta sendo navegada).
    let base: PathBuf = vault_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."));
    let target: PathBuf = if dec.header.is_dir() {
        match dest {
            Some(d) => d.to_path_buf(),
            None => base,
        }
    } else {
        match dest {
            Some(d) => {
                if d.is_dir() || trailing_separator(d) {
                    d.join(&dec.meta.name)
                } else {
                    d.to_path_buf()
                }
            }
            None => base.join(&dec.meta.name),
        }
    };
    // Para cofres de pasta, o que não pode existir é a pasta-base que será
    // recriada dentro do destino (o diretório-pai pode muito bem existir).
    let exists_check: PathBuf = if dec.header.is_dir() {
        target.join(&dec.meta.name)
    } else {
        target.clone()
    };
    if exists_check.exists() && !force {
        bail!(
            "'{}' já existe. Use --force para sobrescrever.",
            exists_check.display()
        );
    }

    if dec.header.is_dir() {
        restore_dir(&target, &dec.content[..], &dec.meta)?;
    } else {
        restore_file(&target, &dec.content[..], &dec.meta, force)?;
    }

    // Para cofres de pasta, o "resultado" é a pasta-base restaurada dentro do
    // destino (ex.: abrir o gerenciador de arquivos nela).
    let out_path = if dec.header.is_dir() {
        target.join(&dec.meta.name)
    } else {
        target
    };

    crate::peer::notify_nullguard(&[vault_path, &out_path]);
    Ok(UnlockResult {
        out_path,
        is_dir: dec.header.is_dir(),
    })
}

/// Resultado da descriptografia de um cofre.
///
/// Os buffers `Zeroizing` são mantidos vivos até o fim do uso do chamador,
/// garantindo que a chave/plaintext sejam zerados na memória ao sair de
/// escopo (resistência a análise forense).
pub struct DecryptedVault {
    pub header: Header,
    pub meta: PayloadMeta,
    /// Conteúdo restaurado (plaintext). `Zeroizing`: apagado da RAM ao sair
    /// de escopo — nenhuma cópia desprotegida do arquivo original fica em
    /// memória (resistência a leitura de RAM / core dumps).
    pub content: Zeroizing<Vec<u8>>,
    _vault_bytes: Zeroizing<Vec<u8>>,
    _plaintext: Zeroizing<Vec<u8>>,
}

/// Descriptografa o cofre e devolve header, conteúdo e metadados.
pub fn decrypt_vault(
    vault_path: &Path,
    password: Option<Zeroizing<String>>,
) -> Result<DecryptedVault> {
    // Fail-closed: se o modo guarda está ativo, exige o heartbeat do NullGuard
    // (cobre unlock/run/copy/view/remove — todo caminho que expõe plaintext).
    crate::guard::check()?;
    let data = secure::read_file_with_progress(vault_path)?;
    let vault = Zeroizing::new(data);

    if vault.len() < format::HEADER_LEN {
        bail!("arquivo pequeno demais para ser um cofre NullLock");
    }
    let header = Header::parse(&vault[..format::HEADER_LEN])?;

    // Aritmética checked: um header forjado com ct_len gigante não pode
    // causar overflow nem slice fora dos limites.
    let expected = (format::HEADER_LEN as u64)
        .checked_add(header.ct_len)
        .ok_or_else(|| anyhow::anyhow!("header inválido (tamanho de ciphertext absurdo)"))?;
    if vault.len() as u64 != expected {
        bail!(
            "tamanho do cofre não bate com o header (esperado {expected}, encontrado {})",
            vault.len()
        );
    }

    let cipher = Cipher::from_id(header.cipher_id)?;
    let password = match password {
        Some(p) => p,
        None => ui::prompt_password("senha do cofre")?,
    };

    ui::step(&format!(
        "derivando chave (Argon2id, {} MiB)…",
        header.mem_kib / 1024
    ));
    let key = crypto::derive_key(
        password.as_bytes(),
        &header.salt,
        header.mem_kib,
        header.iterations,
        header.parallelism as u32,
    )?;
    drop(password);

    let ct_start = format::HEADER_LEN;
    let ct_end = ct_start + header.ct_len as usize;
    let ct = &vault[ct_start..ct_end];

    ui::step(&format!("decifrando com {}…", cipher.name()));
    let plain = crypto::open(cipher, &key, &header.nonce, ct)?;
    drop(key);

    // Remove o padding: os primeiros payload_len bytes são o payload real.
    let payload_len = header.payload_len as usize;
    if payload_len > plain.len() {
        bail!("header inconsistente (payload maior que o plaintext)");
    }
    let compressed = &plain[..payload_len];
    let raw = payload::decompress(compressed, header.compress_id)?;
    let raw = Zeroizing::new(raw);
    let raw_payload = payload::unwrap_raw(&raw)?;
    let (meta, content) = payload::parse_payload(raw_payload)?;

    if !meta.name.is_empty() {
        validate_restore_name(&meta.name)?;
    }

    Ok(DecryptedVault {
        header,
        meta,
        content: Zeroizing::new(content.to_vec()),
        _vault_bytes: vault,
        _plaintext: plain,
    })
}

pub struct RemovalResult {
    pub out_path: PathBuf,
}

/// Remove um bloco do cofre: depois de conferir a senha, libera o arquivo ou
/// pasta original ao lado do bloco (se ainda não estiver lá) e apaga o
/// `.nullock` com sobrescrita destrutiva (shred) — não sobra nada do bloco.
pub fn remove_vault(
    vault_path: &Path,
    force: bool,
    password: Option<Zeroizing<String>>,
) -> Result<RemovalResult> {
    let dec = decrypt_vault(vault_path, password)?;
    let parent = vault_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."));

    // Se o original já estiver ao lado do bloco, ele está liberado — basta
    // apagar o cofre. Caso contrário, restaura antes de apagar.
    let out_path = if dec.header.is_dir() {
        let base = parent.join(&dec.meta.name);
        if !base.exists() {
            restore_dir(&parent, &dec.content[..], &dec.meta)?;
        }
        base
    } else {
        let target = parent.join(&dec.meta.name);
        if !target.exists() {
            restore_file(&target, &dec.content[..], &dec.meta, force)?;
        }
        target
    };

    secure::shred_and_remove(vault_path)?;
    crate::peer::notify_nullguard(&[vault_path, &out_path]);
    Ok(RemovalResult { out_path })
}

fn restore_file(target: &Path, content: &[u8], meta: &PayloadMeta, force: bool) -> Result<()> {
    if content.len() as u64 != meta.orig_size {
        bail!(
            "tamanho restaurado ({} bytes) não bate com o original ({} bytes) — dados corrompidos",
            content.len(),
            meta.orig_size
        );
    }
    if let Some(parent) = target.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent)
            .with_context(|| format!("não foi possível criar '{}'", parent.display()))?;
    }
    secure::write_file_with_progress(target, content, force)?;
    restore_mode(target, meta.mode)?;
    ui::ok(&format!(
        "restaurado '{}' ({} bytes)",
        target.display(),
        content.len()
    ));
    Ok(())
}

fn restore_dir(target: &Path, content: &[u8], meta: &PayloadMeta) -> Result<()> {
    fs::create_dir_all(target)
        .with_context(|| format!("não foi possível criar '{}'", target.display()))?;
    payload::safe_unpack_tar(content, target)?;
    // A permissão armazenada é a da pasta-base original — deve ser aplicada à
    // pasta restaurada, nunca ao diretório de destino (que pode ser lido de
    // escrita por terceiros, ex.: /tmp — chmod nele daria EPERM).
    let base = target.join(&meta.name);
    restore_mode(&base, meta.mode)?;
    ui::ok(&format!("pasta restaurada em '{}'", base.display()));
    Ok(())
}

/// True se o caminho termina com o separador de diretório (ex.: "saida/").
fn trailing_separator(p: &Path) -> bool {
    let s = p.as_os_str().to_string_lossy();
    s.ends_with('/') || s.ends_with(std::path::MAIN_SEPARATOR)
}

/// Permissões do arquivo para embutir no payload (portável: Unix preserva,
/// outras plataformas usam um padrão sensato).
#[cfg(unix)]
fn mode_of(meta: &fs::Metadata) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    meta.permissions().mode() & 0o7777
}

#[cfg(not(unix))]
fn mode_of(_meta: &fs::Metadata) -> u32 {
    0o644
}

#[cfg(unix)]
fn restore_mode(path: &Path, mode: u32) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let perm = fs::Permissions::from_mode(mode & 0o7777);
    fs::set_permissions(path, perm)?;
    Ok(())
}

#[cfg(not(unix))]
fn restore_mode(_path: &Path, _mode: u32) -> Result<()> {
    Ok(())
}

/// Garante que o nome a ser restaurado não fuja do diretório de destino.
fn validate_restore_name(name: &str) -> Result<()> {
    if name.contains('/') || name.contains('\\') || name.contains("..") {
        bail!("nome restaurado contém caminho inválido: {name:?}");
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Info / List
// ---------------------------------------------------------------------------

pub fn info(vault_path: &Path) -> Result<()> {
    let data = fs::read(vault_path)
        .with_context(|| format!("não foi possível ler '{}'", vault_path.display()))?;
    if data.len() < format::HEADER_LEN {
        bail!("arquivo pequeno demais para ser um cofre NullLock");
    }
    let header = Header::parse(&data[..format::HEADER_LEN])?;
    let cipher = Cipher::from_id(header.cipher_id)?;
    let compress = match header.compress_id {
        COMPRESS_ZSTD => "zstd (nível 6)".to_string(),
        _ => "nenhuma".to_string(),
    };

    ui::ok(&format!("cofre: {}", vault_path.display()));
    println!(
        "  formato      : nullock (extensão .{}, versão {})",
        VAULT_EXT,
        format::FORMAT_VERSION
    );
    println!("  tipo         : {}", if header.is_dir() { "pasta (arquivo tar)" } else { "arquivo" });
    println!("  cifra        : {}", cipher.name());
    println!("  compressão   : {}", compress);
    println!(
        "  KDF          : Argon2id, {} MiB, {} iterações, {} paralelismo",
        header.mem_kib / 1024,
        header.iterations,
        header.parallelism
    );
    println!(
        "  ciphertext   : {} bytes (múltiplo de {})",
        header.ct_len,
        format::PAD_BLOCK
    );
    println!("  nome original: {}", ui::purple("🔒 oculto (cifrado)"));
    println!("  integridade  : tag de autenticação (16B)");
    Ok(())
}

pub fn list(dir: &Path) -> Result<Vec<PathBuf>> {
    let entries = fs::read_dir(dir)
        .with_context(|| format!("não foi possível ler '{}'", dir.display()))?;
    let mut vaults = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().map(|e| e == VAULT_EXT).unwrap_or(false) {
            vaults.push(path);
        }
    }
    vaults.sort();
    for v in &vaults {
        let meta = fs::metadata(v)?;
        let size = meta.len();
        let name = v
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        println!(
            "  {}  {:>10} bytes  {}",
            ui::purple(&name),
            size,
            ui::gray(&humansize(size))
        );
    }
    if vaults.is_empty() {
        ui::warn("nenhum cofre .nullock encontrado neste diretório");
    }
    Ok(vaults)
}

fn humansize(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
    let mut v = bytes as f64;
    let mut u = 0;
    while v >= 1024.0 && u < UNITS.len() - 1 {
        v /= 1024.0;
        u += 1;
    }
    format!("{v:.1} {}", UNITS[u])
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn file_stem_name(path: &Path) -> String {
    path.file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default()
}

/// Caminho do cofre: `arquivo.pdf` → `arquivo.pdf.nullock`.
fn vault_path_for(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(".");
    name.push(VAULT_EXT);
    PathBuf::from(name)
}

/// Cria o tar em memória da pasta, preservando nomes, permissões e symlinks.
///
/// Caminhada própria em vez de `append_dir_all`: a crate `tar` recusa sockets
/// ("socket can not be archived") — aqui eles são pulados com um aviso (o GNU
/// tar também os ignora). Symlinks são preservados como symlinks
/// (`follow_symlinks(false)`): nada fora da pasta é incluído nem destruído.
fn build_tar(dir: &Path, base: &str) -> Result<Vec<u8>> {
    let mut buf: Vec<u8> = Vec::new();
    {
        let mut builder = tar::Builder::new(Cursor::new(&mut buf));
        builder.follow_symlinks(false);
        append_tree(&mut builder, dir, Path::new(base))?;
        builder
            .finish()
            .context("falha ao finalizar o tar")?;
    }
    Ok(buf)
}

/// Adiciona `src` (e recursivamente seu conteúdo) ao tar sob o nome `ar`.
/// Pula sockets (impossíveis de arquivar) e nunca segue symlinks.
fn append_tree<W: std::io::Write>(
    builder: &mut tar::Builder<W>,
    src: &Path,
    ar: &Path,
) -> Result<()> {
    let meta = fs::symlink_metadata(src)
        .with_context(|| format!("não foi possível acessar '{}'", src.display()))?;

    // Sockets (ex.: .sock de servidores locais) não podem ser arquivados —
    // o GNU tar também os ignora. Pula com aviso, o resto segue intacto.
    #[cfg(unix)]
    {
        use std::os::unix::fs::FileTypeExt;
        if meta.file_type().is_socket() {
            ui::warn(&format!(
                "ignorando socket '{}' (não pode ser arquivado)",
                src.display()
            ));
            return Ok(());
        }
    }

    if meta.is_dir() {
        builder
            .append_path_with_name(src, ar)
            .with_context(|| format!("falha ao arquivar '{}'", src.display()))?;
        let rd = fs::read_dir(src)
            .with_context(|| format!("não foi possível ler '{}'", src.display()))?;
        for entry in rd.flatten() {
            let child_ar = ar.join(entry.file_name());
            append_tree(builder, &entry.path(), &child_ar)?;
        }
        return Ok(());
    }

    builder
        .append_path_with_name(src, ar)
        .with_context(|| format!("falha ao arquivar '{}'", src.display()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write as _;

    fn tmpdir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("nullock-vault-test-{}-{tag}", std::process::id()));
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn fast_opts(password: &str) -> LockOptions {
        LockOptions {
            password: Some(Zeroizing::new(password.to_string())),
            // Parâmetros leves só para os testes não ficarem lentos.
            mem_kib: 8192,
            iterations: 1,
            ..Default::default()
        }
    }

    #[test]
    fn lock_unlock_roundtrip() {
        let dir = tmpdir("roundtrip");
        let orig = dir.join("segredo.txt");
        let mut f = fs::File::create(&orig).unwrap();
        f.write_all(b"conteudo super secreto do NullLock").unwrap();
        drop(f);

        let opts = fast_opts("senha-teste");
        let vault = lock_file(&orig, &opts).unwrap();
        assert!(vault.exists());
        assert!(!orig.exists(), "original deve ser removido por padrão");

        let res = unlock(&vault, Some(&dir), false, Some(Zeroizing::new("senha-teste".to_string()))).unwrap();
        let restored = fs::read(&res.out_path).unwrap();
        assert_eq!(restored, b"conteudo super secreto do NullLock");

        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn wrong_password_fails() {
        let dir = tmpdir("wrongpass");
        let orig = dir.join("a.txt");
        fs::write(&orig, b"dados").unwrap();

        let opts = fast_opts("correta");
        let vault = lock_file(&orig, &opts).unwrap();

        let err = unlock(&vault, Some(&dir), false, Some(Zeroizing::new("errada".to_string())));
        assert!(err.is_err(), "senha errada deve falhar com integridade");

        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn tampered_vault_rejected() {
        let dir = tmpdir("tamper");
        let orig = dir.join("b.txt");
        fs::write(&orig, b"dados").unwrap();

        let opts = fast_opts("senha");
        let vault = lock_file(&orig, &opts).unwrap();

        // Corrompe um byte do ciphertext.
        let mut data = fs::read(&vault).unwrap();
        let mid = data.len() / 2;
        data[mid] ^= 0x01;
        fs::write(&vault, &data).unwrap();

        let err = unlock(&vault, Some(&dir), false, Some(Zeroizing::new("senha".to_string())));
        assert!(err.is_err(), "cofre adulterado deve falhar na autenticação");

        fs::remove_dir_all(&dir).ok();
    }

    #[cfg(unix)]
    #[test]
    fn lock_dir_everything_roundtrip() {
        // Garantia "qualquer tipo de arquivo": extensões quaisquer (ou
        // nenhuma), nomes unicode/não-UTF8/ocultos, arquivo vazio, binário
        // grande, subpastas vazias e fundas, muitos arquivos, somente-leitura
        // e socket (que é pulado) — tudo tranca e volta byte a byte.
        use std::collections::BTreeMap;
        use std::ffi::OsStr;
        use std::os::unix::ffi::{OsStrExt, OsStringExt};
        use std::os::unix::fs::PermissionsExt;

        let dir = tmpdir("everything");
        let project = dir.join("projeto");
        fs::create_dir_all(&project).unwrap();

        // Nomes e extensões de todo tipo.
        fs::write(project.join("sem_extensao"), b"sem extensao").unwrap();
        fs::write(project.join("vault.nullock"), b"extensao de cofre").unwrap();
        fs::write(project.join("ARQUIVO.TAR.GZ"), b"maiusculas").unwrap();
        fs::write(project.join("arquivo (1).pdf"), b"parenteses").unwrap();
        fs::write(project.join("dados-çãé.bin"), b"unicode").unwrap();
        fs::write(project.join("emoji-🙂.txt"), b"emoji").unwrap();
        fs::write(project.join("espaços aqui .txt"), b"espacos").unwrap();
        fs::write(project.join(".hidden"), b"oculto").unwrap();
        fs::write(project.join(".escondido.nullock"), b"oculto cofre").unwrap();
        fs::write(project.join("vazio.txt"), b"").unwrap();
        // Nome não-UTF8 (bytes crus) — preservado como está.
        fs::write(project.join(OsStr::from_bytes(b"raw-\xFF-name")), b"bytes crus").unwrap();
        // Binário maior.
        let big: Vec<u8> = (0..1_000_000u32).map(|i| (i % 251) as u8).collect();
        fs::write(project.join("binario.bin"), &big).unwrap();

        // Estrutura: subpasta vazia, pasta funda, lote com muitos arquivos.
        fs::create_dir_all(project.join("vazia")).unwrap();
        fs::create_dir_all(project.join("a/b/c/d/e")).unwrap();
        fs::write(project.join("a/b/c/d/e").join("fundo.txt"), b"fundo").unwrap();
        fs::create_dir_all(project.join("lote")).unwrap();
        for i in 0..600 {
            fs::write(project.join("lote").join(format!("f{i:04}.dat")), format!("conteudo {i}").as_bytes()).unwrap();
        }

        // Arquivo somente-leitura (permissão precisa voltar igual).
        let ro = project.join("somente-leitura.txt");
        fs::write(&ro, b"ro").unwrap();
        fs::set_permissions(&ro, fs::Permissions::from_mode(0o444)).unwrap();

        // Socket unix dentro da pasta: precisa ser pulado (não arquivável).
        let _listener = std::os::unix::net::UnixListener::bind(project.join("server.sock")).unwrap();

        fn snapshot(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
            let mut map = BTreeMap::new();
            let mut stack = vec![root.to_path_buf()];
            while let Some(d) = stack.pop() {
                for entry in fs::read_dir(&d).unwrap().flatten() {
                    let p = entry.path();
                    let rel = p.strip_prefix(root).unwrap().to_path_buf();
                    let ft = entry.file_type().unwrap();
                    if ft.is_dir() {
                        stack.push(p);
                    } else if ft.is_symlink() {
                        map.insert(rel, fs::read_link(&p).unwrap().into_os_string().into_vec());
                    } else if ft.is_file() {
                        map.insert(rel, fs::read(&p).unwrap());
                    }
                    // socket/outros não entram (são pulados na trancagem)
                }
            }
            map
        }

        let before = snapshot(&project);
        let opts = fast_opts("senha");
        let vault = lock_dir(&project, &opts).unwrap();
        assert!(!project.exists(), "original deve ser removido por padrão");

        let res = unlock(&vault, Some(&dir), false, Some(Zeroizing::new("senha".to_string()))).unwrap();
        let restored = res.out_path;

        // O socket não pode ter voltado (foi pulado com aviso).
        assert!(!restored.join("server.sock").exists());
        // Tudo o mais voltou byte a byte.
        let after = snapshot(&restored);
        assert_eq!(before, after, "conteúdo restaurado difere do original");
        // Permissão do arquivo somente-leitura preservada.
        let m = fs::metadata(restored.join("somente-leitura.txt")).unwrap().permissions().mode() & 0o777;
        assert_eq!(m, 0o444, "permissão do arquivo read-only não voltou");

        fs::remove_dir_all(&dir).ok();
    }

    #[cfg(unix)]
    #[test]
    fn lock_dir_preserves_symlinks_without_following() {
        // Regressão (GUI): pasta com symlink para FORA — o link não pode ser
        // seguido (nem incluído como conteúdo, nem destruído ao trancar) e
        // deve voltar como symlink ao destrancar.
        use std::os::unix::fs::symlink;
        let dir = tmpdir("symlink");
        let project = dir.join("projeto");
        fs::create_dir_all(&project).unwrap();
        fs::write(project.join("real.txt"), b"dentro").unwrap();
        fs::write(dir.join("externo.txt"), b"externo").unwrap();
        symlink(dir.join("externo.txt"), project.join("link.txt")).unwrap();

        let opts = fast_opts("senha");
        let vault = lock_dir(&project, &opts).unwrap();
        assert!(!project.exists(), "original deve ser removido por padrão");
        // O alvo fora da pasta sobrevive intacto (não foi seguido nem shredado).
        assert_eq!(fs::read_to_string(dir.join("externo.txt")).unwrap(), "externo");

        let res = unlock(&vault, Some(&dir), false, Some(Zeroizing::new("senha".to_string()))).unwrap();
        assert!(res.out_path.join("real.txt").exists());
        // O symlink volta como symlink apontando para o mesmo alvo.
        let link = fs::read_link(res.out_path.join("link.txt")).unwrap();
        assert_eq!(link, dir.join("externo.txt"));

        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn lock_dir_roundtrip() {
        let dir = tmpdir("lockdir");
        let project = dir.join("projeto");
        fs::create_dir_all(project.join("src")).unwrap();
        fs::write(project.join("src").join("main.rs"), b"fn main() {}").unwrap();
        fs::write(project.join("README.md"), b"# projeto").unwrap();

        let opts = fast_opts("senha-dir");
        let vault = lock_dir(&project, &opts).unwrap();
        assert!(vault.exists());
        assert!(!project.exists());

        let out = dir.join("restaurado");
        let res = unlock(&vault, Some(&out), false, Some(Zeroizing::new("senha-dir".to_string()))).unwrap();
        assert_eq!(res.out_path, out.join("projeto"));
        assert!(res.out_path.join("src").join("main.rs").exists());
        assert_eq!(
            fs::read_to_string(res.out_path.join("README.md")).unwrap(),
            "# projeto"
        );

        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn unlock_defaults_to_vault_parent() {
        // Regressão (GUI): destrancar sem destino explícito não pode restaurar
        // no cwd do processo (que na janela nativa é o diretório de lançamento,
        // não a pasta navegada) — o original volta ao lado do cofre, de onde
        // foi trancado.
        let dir = tmpdir("defaultdest");
        let project = dir.join("projeto");
        fs::create_dir_all(project.join("src")).unwrap();
        fs::write(project.join("src").join("main.rs"), b"fn main() {}").unwrap();

        let opts = fast_opts("senha");
        let vault = lock_dir(&project, &opts).unwrap();
        assert!(!project.exists());

        // Pasta: sem destino, restaura no diretório do cofre.
        let res = unlock(&vault, None, false, Some(Zeroizing::new("senha".to_string()))).unwrap();
        assert_eq!(res.out_path, dir.join("projeto"));
        assert!(res.out_path.join("src").join("main.rs").exists());

        // Arquivo: idem — volta ao lado do bloco, não ao cwd do teste.
        let f = dir.join("a.txt");
        fs::write(&f, b"dados").unwrap();
        let vault2 = lock_file(&f, &opts).unwrap();
        let res2 = unlock(&vault2, None, false, Some(Zeroizing::new("senha".to_string()))).unwrap();
        assert_eq!(res2.out_path, dir.join("a.txt"));
        assert_eq!(fs::read_to_string(&res2.out_path).unwrap(), "dados");

        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn relock_overwrites_existing_vault() {
        let dir = tmpdir("relock");
        let orig = dir.join("c.txt");
        fs::write(&orig, b"oi").unwrap();
        let opts = fast_opts("senha");
        let vault = lock_file(&orig, &opts).unwrap();
        assert!(vault.exists());
        assert!(!orig.exists());

        // Destranca: o original volta ao lado do cofre (que permanece).
        unlock(&vault, Some(&dir), false, Some(Zeroizing::new("senha".to_string()))).unwrap();
        assert!(orig.exists());
        assert!(vault.exists());

        // Tranca de novo: o cofre homônimo já existe e deve ser sobrescrito,
        // não falhar com "File exists".
        let vault2 = lock_file(&orig, &opts).unwrap();
        assert_eq!(vault, vault2);
        assert!(!orig.exists());
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn unlock_dir_into_existing_dest_keeps_dest_mode() {
        // Regressão: destrancar uma pasta num destino já existente (ex.: /tmp)
        // não pode aplicar a permissão armazenada no próprio destino (EPERM).
        let dir = tmpdir("destmode");
        let project = dir.join("projeto");
        fs::create_dir_all(project.join("src")).unwrap();
        fs::write(project.join("src").join("main.rs"), b"fn main() {}").unwrap();

        let opts = fast_opts("senha");
        let vault = lock_dir(&project, &opts).unwrap();

        let dest = dir.join("saida");
        fs::create_dir_all(&dest).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&dest, fs::Permissions::from_mode(0o700)).unwrap();
        }

        let res = unlock(&vault, Some(&dest), false, Some(Zeroizing::new("senha".to_string()))).unwrap();
        assert!(res.out_path.join("src").join("main.rs").exists());

        // O destino original não pode ter sido alterado.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&dest).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o700, "o diretório de destino foi alterado");
        }

        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn keep_original_flag() {
        let dir = tmpdir("keep");
        let orig = dir.join("c.txt");
        fs::write(&orig, b"oi").unwrap();
        let mut opts = fast_opts("senha");
        opts.keep_original = true;
        lock_file(&orig, &opts).unwrap();
        assert!(orig.exists());
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn force_overwrites_existing() {
        let dir = tmpdir("force");
        let orig = dir.join("d.txt");
        fs::write(&orig, b"conteudo novo").unwrap();

        let opts = fast_opts("senha");
        let vault = lock_file(&orig, &opts).unwrap();

        // Destino já existe: sem --force deve falhar…
        let existing = dir.join("d.txt");
        fs::write(&existing, b"velho").unwrap();
        assert!(unlock(&vault, Some(&dir), false, Some(Zeroizing::new("senha".to_string()))).is_err());

        // …e com --force deve sobrescrever de verdade.
        unlock(&vault, Some(&dir), true, Some(Zeroizing::new("senha".to_string()))).unwrap();
        assert_eq!(fs::read_to_string(&existing).unwrap(), "conteudo novo");

        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn short_file_is_clean_error() {
        // Arquivo menor que o header não pode causar panic (index out of range).
        let dir = tmpdir("short");
        let junk = dir.join("lixo.nullock");
        fs::write(&junk, b"curto").unwrap();
        let err = unlock(&junk, Some(&dir), false, Some(Zeroizing::new("x".to_string())));
        assert!(err.is_err());
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn crafted_ct_len_overflow_rejected() {
        // Header forjado com ct_len = u64::MAX não pode vazar/panicar.
        let dir = tmpdir("crafted");
        let fake = dir.join("fake.nullock");
        let mut h = Header::default_for_test();
        h.ct_len = u64::MAX;
        let mut bytes = h.serialize().to_vec();
        bytes.extend_from_slice(&[0u8; 16]);
        fs::write(&fake, &bytes).unwrap();
        let err = unlock(&fake, Some(&dir), false, Some(Zeroizing::new("x".to_string())));
        assert!(err.is_err());
        fs::remove_dir_all(&dir).ok();
    }
}
