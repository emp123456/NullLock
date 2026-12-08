//! Payload criptografado: metadados + conteúdo.
//!
//! Tudo o que está aqui é cifrado dentro do contêiner — inclusive o nome
//! original do arquivo, as permissões do SO e o tamanho real.
//!
//! ```text
//! payload bruto (sem compressão):
//!   nome (u16 LE + bytes UTF-8)
//!   modo do SO (u32 LE)
//!   tamanho original (u64 LE)
//!   conteúdo (bytes crus; tar para pastas)
//!
//! payload no contêiner:
//!   [tamanho bruto u64 LE][payload bruto]
//!   → comprimido (zstd) → + padding aleatório → cifrado (AEAD)
//! ```
//!
//! O prefixo `u64` com o tamanho bruto permite validar a descompressão e
//! limitar o consumo de memória.

use std::io::{Cursor, Read};
use std::path::Path;

use anyhow::{bail, Result};

use crate::format::{COMPRESS_NONE, COMPRESS_ZSTD};

pub const ZSTD_LEVEL: i32 = 6;

/// Teto de segurança contra "zip bombs": recusa payloads acima de 1 GiB.
pub const MAX_PAYLOAD: u64 = 1 << 30;

#[derive(Clone, Debug)]
pub struct PayloadMeta {
    pub name: String,
    pub mode: u32,
    pub orig_size: u64,
}

/// Constrói o payload bruto (sem compressão) com metadados + conteúdo.
pub fn build_payload(name: &str, mode: u32, orig_size: u64, content: &[u8]) -> Result<Vec<u8>> {
    let name_bytes = name.as_bytes();
    if name_bytes.len() > u16::MAX as usize {
        bail!("nome do arquivo longo demais");
    }
    let mut out = Vec::with_capacity(2 + name_bytes.len() + 4 + 8 + content.len());
    out.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
    out.extend_from_slice(name_bytes);
    out.extend_from_slice(&mode.to_le_bytes());
    out.extend_from_slice(&orig_size.to_le_bytes());
    out.extend_from_slice(content);
    Ok(out)
}

/// Interpreta o payload bruto em metadados + conteúdo.
pub fn parse_payload(data: &[u8]) -> Result<(PayloadMeta, &[u8])> {
    if data.len() < 2 + 4 + 8 {
        bail!("payload corrompido (curto demais)");
    }
    let name_len = u16::from_le_bytes(data[0..2].try_into()?) as usize;
    let start = 2 + name_len;
    if data.len() < start + 4 + 8 {
        bail!("payload corrompido (nome inválido)");
    }
    let name = String::from_utf8(data[2..start].to_vec())
        .map_err(|_| anyhow::anyhow!("nome do arquivo não é UTF-8 válido"))?;
    let mode = u32::from_le_bytes(data[start..start + 4].try_into()?);
    let orig_size = u64::from_le_bytes(data[start + 4..start + 12].try_into()?);
    let content = &data[start + 12..];
    Ok((
        PayloadMeta {
            name,
            mode,
            orig_size,
        },
        content,
    ))
}

/// Prefixa o payload bruto com seu próprio tamanho (u64 LE).
pub fn wrap_raw(raw: &[u8]) -> Result<Vec<u8>> {
    let mut out = Vec::with_capacity(8 + raw.len());
    out.extend_from_slice(&(raw.len() as u64).to_le_bytes());
    out.extend_from_slice(raw);
    Ok(out)
}

/// Remove o prefixo de tamanho e valida a integridade estrutural.
pub fn unwrap_raw(data: &[u8]) -> Result<&[u8]> {
    if data.len() < 8 {
        bail!("payload corrompido (sem cabeçalho de tamanho)");
    }
    let declared = u64::from_le_bytes(data[0..8].try_into()?);
    if declared as usize != data.len() - 8 {
        bail!("payload não corresponde ao tamanho declarado");
    }
    Ok(&data[8..])
}

/// Comprime com zstd (nível 6). `COMPRESS_NONE` é usado para dados já
/// incompressíveis se o usuário pedir `--no-compress`.
pub fn compress(data: &[u8], compress_id: u8) -> Result<Vec<u8>> {
    match compress_id {
        COMPRESS_NONE => Ok(data.to_vec()),
        COMPRESS_ZSTD => {
            let mut src = Cursor::new(data);
            let out = zstd::stream::encode_all(&mut src, ZSTD_LEVEL)
                .map_err(|e| anyhow::anyhow!("falha ao comprimir: {e}"))?;
            Ok(out)
        }
        other => bail!("compressão desconhecida (id {other})"),
    }
}

/// Descomprime o payload com teto de memória contra zip bombs.
pub fn decompress(data: &[u8], compress_id: u8) -> Result<Vec<u8>> {
    match compress_id {
        COMPRESS_NONE => Ok(data.to_vec()),
        COMPRESS_ZSTD => {
            let mut src = Cursor::new(data);
            let mut decoder = zstd::stream::read::Decoder::new(&mut src)
                .map_err(|e| anyhow::anyhow!("falha ao descomprimir: {e}"))?;
            let mut out: Vec<u8> = Vec::new();
            let mut buf = vec![0u8; 64 * 1024];
            loop {
                let n = decoder.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                out.extend_from_slice(&buf[..n]);
                if out.len() as u64 > MAX_PAYLOAD {
                    bail!("payload excede o teto de segurança de {} GiB", MAX_PAYLOAD >> 30);
                }
            }
            Ok(out)
        }
        other => bail!("compressão desconhecida (id {other})"),
    }
}

/// Extrai um arquivo tar de forma segura: rejeita caminhos absolutos e
/// `..`, impedindo escrita fora do diretório de destino.
pub fn safe_unpack_tar(tar_bytes: &[u8], dest: &Path) -> Result<()> {
    let mut archive = tar::Archive::new(Cursor::new(tar_bytes));
    let entries = archive
        .entries()
        .map_err(|e| anyhow::anyhow!("falha ao ler tar: {e}"))?;

    let mut names = Vec::new();
    for entry in entries {
        let mut entry = entry.map_err(|e| anyhow::anyhow!("falha ao ler entrada do tar: {e}"))?;
        let path = entry
            .path()
            .map_err(|e| anyhow::anyhow!("caminho inválido no tar: {e}"))?
            .to_path_buf();
        validate_tar_path(&path)?;
        entry
            .unpack_in(dest)
            .map_err(|e| anyhow::anyhow!("falha ao extrair '{}': {e}", path.display()))?;
        names.push(path);
    }

    if names.is_empty() {
        bail!("o cofre de pasta está vazio ou corrompido");
    }
    Ok(())
}

fn validate_tar_path(path: &Path) -> Result<()> {
    if path.is_absolute() {
        bail!("caminho absoluto rejeitado no tar: {}", path.display());
    }
    for comp in path.components() {
        use std::path::Component;
        if let Component::ParentDir = comp {
            bail!("traversal de diretório rejeitado no tar: {}", path.display());
        }
        if let Component::Prefix(_) = comp {
            bail!("prefixo de caminho rejeitado no tar: {}", path.display());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn payload_roundtrip() {
        let content = b"conteudo do arquivo 1234567890";
        let raw = build_payload("segredo.pdf", 0o644, content.len() as u64, content).unwrap();
        let (meta, data) = parse_payload(&raw).unwrap();
        assert_eq!(meta.name, "segredo.pdf");
        assert_eq!(meta.mode, 0o644);
        assert_eq!(meta.orig_size, content.len() as u64);
        assert_eq!(data, content);
    }

    #[test]
    fn compress_roundtrip() {
        let data = vec![b'A'; 100_000];
        let wrapped = wrap_raw(&data).unwrap();
        let c = compress(&wrapped, COMPRESS_ZSTD).unwrap();
        assert!(c.len() < wrapped.len());
        let d = decompress(&c, COMPRESS_ZSTD).unwrap();
        let raw = unwrap_raw(&d).unwrap();
        assert_eq!(raw, &data[..]);
    }

    #[test]
    fn tampered_compress_detected() {
        let data = vec![b'B'; 10_000];
        let c = compress(&data, COMPRESS_ZSTD).unwrap();
        let mut bad = c.clone();
        bad[5] ^= 0x55;
        assert!(decompress(&bad, COMPRESS_ZSTD).is_err());
    }

    #[test]
    fn wrap_unwrap_validation() {
        let raw = b"abc";
        let w = wrap_raw(raw).unwrap();
        assert_eq!(unwrap_raw(&w).unwrap(), raw);
        let mut bad = w.clone();
        bad[0] = 99;
        assert!(unwrap_raw(&bad).is_err());
    }
}
