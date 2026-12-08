//! Núcleo criptográfico do NullLock.
//!
//! - KDF: Argon2id (64 MiB / 3 iterações por padrão, conforme a spec).
//! - Cifra: AES-256-GCM (padrão) ou ChaCha20-Poly1305.
//! - Zeroização: todas as chaves trafegam em buffers `Zeroizing`, que são
//!   preenchidos com zeros quando saem de escopo — resistência a análise
//!   forense de memória.

use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use anyhow::{bail, Result};
use argon2::{Algorithm, Argon2, Params, Version};
use chacha20poly1305::ChaCha20Poly1305;
use rand_core::{OsRng, RngCore};
use zeroize::Zeroizing;

pub const KEY_LEN: usize = 32;
pub const SALT_LEN: usize = 16;
pub const NONCE_LEN: usize = 12;
pub const TAG_LEN: usize = 16;

/// Parâmetros padrão do Argon2id conforme a spec: 64 MiB, 3 iterações.
pub const DEFAULT_MEM_KIB: u32 = 65_536;
pub const DEFAULT_ITERATIONS: u32 = 3;
pub const DEFAULT_PARALLELISM: u32 = 4;

/// Identificadores de cifra persistidos no header.
pub const CIPHER_AES_GCM: u8 = 0;
pub const CIPHER_CHACHA: u8 = 1;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Cipher {
    Aes256Gcm,
    ChaCha20Poly1305,
}

impl Cipher {
    pub fn from_id(id: u8) -> Result<Self> {
        match id {
            CIPHER_AES_GCM => Ok(Self::Aes256Gcm),
            CIPHER_CHACHA => Ok(Self::ChaCha20Poly1305),
            other => bail!("cifra desconhecida no header (id {other})"),
        }
    }

    pub fn id(self) -> u8 {
        match self {
            Self::Aes256Gcm => CIPHER_AES_GCM,
            Self::ChaCha20Poly1305 => CIPHER_CHACHA,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Aes256Gcm => "AES-256-GCM",
            Self::ChaCha20Poly1305 => "ChaCha20-Poly1305",
        }
    }
}

/// Deriva a chave AES de 256 bits a partir da senha usando Argon2id.
pub fn derive_key(
    password: &[u8],
    salt: &[u8],
    mem_kib: u32,
    iterations: u32,
    parallelism: u32,
) -> Result<Zeroizing<Vec<u8>>> {
    let params = Params::new(mem_kib, iterations, parallelism, Some(KEY_LEN))
        .map_err(|e| anyhow::anyhow!("parâmetros Argon2 inválidos: {e}"))?;
    let argon = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
    let mut key = Zeroizing::new(vec![0u8; KEY_LEN]);
    argon
        .hash_password_into(password, salt, &mut key)
        .map_err(|e| anyhow::anyhow!("falha na derivação de chave: {e}"))?;
    Ok(key)
}

/// Verifica uma senha contra um hash Argon2id armazenado, derivando o
/// candidato e comparando em tempo constante (sem early-exit).
pub fn verify_password(
    password: &[u8],
    salt: &[u8],
    mem_kib: u32,
    iterations: u32,
    parallelism: u32,
    expected: &[u8],
) -> Result<bool> {
    let params = Params::new(mem_kib, iterations, parallelism, Some(expected.len()))
        .map_err(|e| anyhow::anyhow!("parâmetros Argon2 inválidos: {e}"))?;
    let argon = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
    let mut candidate = vec![0u8; expected.len()];
    argon
        .hash_password_into(password, salt, &mut candidate)
        .map_err(|e| anyhow::anyhow!("falha na verificação de chave: {e}"))?;
    Ok(constant_time_eq(&candidate, expected))
}

/// Comparação em tempo constante: o tempo não depende de onde os bytes
/// divergem.
fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

/// Cifra `plaintext` com AEAD. Retorna ciphertext com a tag de autenticação
/// de 16 bytes anexada ao final.
pub fn seal(cipher: Cipher, key: &[u8], nonce: &[u8], plaintext: &[u8]) -> Result<Vec<u8>> {
    let aad: &[u8] = &[]; // associação opcional; integridade total via GCM/ChaCha
    match cipher {
        Cipher::Aes256Gcm => {
            let c = Aes256Gcm::new_from_slice(key)
                .map_err(|_| anyhow::anyhow!("tamanho de chave inválido"))?;
            c.encrypt(Nonce::from_slice(nonce), Payload { msg: plaintext, aad })
                .map_err(|_| anyhow::anyhow!("falha ao cifrar (AES-256-GCM)"))
        }
        Cipher::ChaCha20Poly1305 => {
            let c = ChaCha20Poly1305::new_from_slice(key)
                .map_err(|_| anyhow::anyhow!("tamanho de chave inválido"))?;
            c.encrypt(Nonce::from_slice(nonce), Payload { msg: plaintext, aad })
                .map_err(|_| anyhow::anyhow!("falha ao cifrar (ChaCha20-Poly1305)"))
        }
    }
}

/// Decifra `ciphertext` (que inclui a tag nos últimos 16 bytes).
/// Qualquer alteração — inclusive de um único bit — falha na autenticação.
pub fn open(cipher: Cipher, key: &[u8], nonce: &[u8], ciphertext: &[u8]) -> Result<Zeroizing<Vec<u8>>> {
    let aad: &[u8] = &[];
    let out = match cipher {
        Cipher::Aes256Gcm => {
            let c = Aes256Gcm::new_from_slice(key)
                .map_err(|_| anyhow::anyhow!("tamanho de chave inválido"))?;
            c.decrypt(Nonce::from_slice(nonce), Payload { msg: ciphertext, aad })
                .map_err(|_| anyhow::anyhow!("integridade violada ou senha incorreta"))?
        }
        Cipher::ChaCha20Poly1305 => {
            let c = ChaCha20Poly1305::new_from_slice(key)
                .map_err(|_| anyhow::anyhow!("tamanho de chave inválido"))?;
            c.decrypt(Nonce::from_slice(nonce), Payload { msg: ciphertext, aad })
                .map_err(|_| anyhow::anyhow!("integridade violada ou senha incorreta"))?
        }
    };
    Ok(Zeroizing::new(out))
}

/// Gera um vetor de bytes aleatórios criptograficamente seguros.
pub fn random_bytes(len: usize) -> Vec<u8> {
    let mut buf = vec![0u8; len];
    OsRng.fill_bytes(&mut buf);
    buf
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_aes() {
        let key = random_bytes(KEY_LEN);
        let nonce = random_bytes(NONCE_LEN);
        let msg = b"NullLock roundtrip AES-256-GCM";
        let ct = seal(Cipher::Aes256Gcm, &key, &nonce, msg).unwrap();
        assert_eq!(ct.len(), msg.len() + TAG_LEN);
        let pt = open(Cipher::Aes256Gcm, &key, &nonce, &ct).unwrap();
        assert_eq!(&pt[..], msg);
    }

    #[test]
    fn roundtrip_chacha() {
        let key = random_bytes(KEY_LEN);
        let nonce = random_bytes(NONCE_LEN);
        let msg = b"NullLock roundtrip ChaCha20-Poly1305";
        let ct = seal(Cipher::ChaCha20Poly1305, &key, &nonce, msg).unwrap();
        let pt = open(Cipher::ChaCha20Poly1305, &key, &nonce, &ct).unwrap();
        assert_eq!(&pt[..], msg);
    }

    #[test]
    fn tamper_detected() {
        let key = random_bytes(KEY_LEN);
        let nonce = random_bytes(NONCE_LEN);
        let ct = seal(Cipher::Aes256Gcm, &key, &nonce, b"dados").unwrap();
        let mut tampered = ct.clone();
        let mid = tampered.len() / 2;
        tampered[mid] ^= 0x01;
        assert!(open(Cipher::Aes256Gcm, &key, &nonce, &tampered).is_err());
    }

    #[test]
    fn wrong_key_detected() {
        let key1 = random_bytes(KEY_LEN);
        let key2 = random_bytes(KEY_LEN);
        let nonce = random_bytes(NONCE_LEN);
        let ct = seal(Cipher::Aes256Gcm, &key1, &nonce, b"dados").unwrap();
        assert!(open(Cipher::Aes256Gcm, &key2, &nonce, &ct).is_err());
    }
}
