//! Formato do contêiner `.nullock`.
//!
//! Layout físico do arquivo (tudo little-endian):
//!
//! ```text
//! ┌─────────────────────────────────────────────────────────────────┐
//! │ HEADER (64 bytes, não secreto)                                  │
//! │   0   magic "NULLOCK" (7B) + versão do formato (1B)             │
//! │   8   salt Argon2id (16B)                                       │
//! │   24  memória Argon2id em KiB (u32)                             │
//! │   28  iterações Argon2id (u32)                                  │
//! │   32  paralelismo Argon2id (u8)                                 │
//! │   33  id da cifra (u8)                                          │
//! │   34  id da compressão (u8)                                     │
//! │   35  flags (u8)                                                │
//! │   36  nonce (12B)                                               │
//! │   48  comprimento do ciphertext, incl. tag (u64)                │
//! │   56  comprimento do plaintext cifrado (payload + padding, u64) │
//! ├─────────────────────────────────────────────────────────────────┤
//! │ CIPHERTEXT: AES-256-GCM / ChaCha20-Poly1305 (payload ‖ padding) │
//! │   + tag de autenticação de 16B anexada                          │
//! └─────────────────────────────────────────────────────────────────┘
//!
//! O padding aleatório oculta o tamanho real dos dados internos: o
//! comprimento do ciphertext é sempre múltiplo de `PAD_BLOCK`.

use anyhow::{bail, Result};

use crate::crypto;

pub const MAGIC: &[u8; 7] = b"NULLOCK";
pub const FORMAT_VERSION: u8 = 1;
pub const HEADER_LEN: usize = 64;

/// Tamanho do bloco de padding: o ciphertext termina sempre em múltiplo disso.
pub const PAD_BLOCK: u64 = 4096;

pub const COMPRESS_NONE: u8 = 0;
pub const COMPRESS_ZSTD: u8 = 1;

pub const FLAG_IS_DIR: u8 = 0x01;
pub const FLAG_HAS_PADDING: u8 = 0x02;

#[derive(Clone, Debug)]
pub struct Header {
    pub salt: [u8; crypto::SALT_LEN],
    pub mem_kib: u32,
    pub iterations: u32,
    pub parallelism: u8,
    pub cipher_id: u8,
    pub compress_id: u8,
    pub flags: u8,
    pub nonce: [u8; crypto::NONCE_LEN],
    pub ct_len: u64,
    pub payload_len: u64,
}

impl Header {
    pub fn is_dir(&self) -> bool {
        self.flags & FLAG_IS_DIR != 0
    }

    pub fn serialize(&self) -> [u8; HEADER_LEN] {
        let mut b = [0u8; HEADER_LEN];
        b[0..7].copy_from_slice(MAGIC);
        b[7] = FORMAT_VERSION;
        b[8..24].copy_from_slice(&self.salt);
        b[24..28].copy_from_slice(&self.mem_kib.to_le_bytes());
        b[28..32].copy_from_slice(&self.iterations.to_le_bytes());
        b[32] = self.parallelism;
        b[33] = self.cipher_id;
        b[34] = self.compress_id;
        b[35] = self.flags;
        b[36..48].copy_from_slice(&self.nonce);
        b[48..56].copy_from_slice(&self.ct_len.to_le_bytes());
        b[56..64].copy_from_slice(&self.payload_len.to_le_bytes());
        b
    }

    pub fn parse(b: &[u8]) -> Result<Self> {
        if b.len() < HEADER_LEN {
            bail!("arquivo pequeno demais para ser um cofre NullLock");
        }
        if &b[0..7] != MAGIC {
            bail!("não é um cofre NullLock (magic inválido)");
        }
        let version = b[7];
        if version != FORMAT_VERSION {
            bail!("versão de formato não suportada: {version}");
        }
        let mut salt = [0u8; crypto::SALT_LEN];
        salt.copy_from_slice(&b[8..24]);
        let mem_kib = u32::from_le_bytes(b[24..28].try_into()?);
        let iterations = u32::from_le_bytes(b[28..32].try_into()?);
        let parallelism = b[32];
        let cipher_id = b[33];
        let compress_id = b[34];
        let flags = b[35];
        let mut nonce = [0u8; crypto::NONCE_LEN];
        nonce.copy_from_slice(&b[36..48]);
        let ct_len = u64::from_le_bytes(b[48..56].try_into()?);
        let payload_len = u64::from_le_bytes(b[56..64].try_into()?);

        if cipher_id > 1 {
            bail!("cifra desconhecida no header (id {cipher_id})");
        }
        if compress_id > 1 {
            bail!("compressão desconhecida no header (id {compress_id})");
        }
        if ct_len < crypto::TAG_LEN as u64 {
            bail!("ciphertext menor que a tag de autenticação — cofre corrompido");
        }
        if payload_len == 0 {
            bail!("cofre vazio ou corrompido");
        }
        // Sanidade contra headers forjados (DoS): Argon2 com memória absurda
        // pediria gigabytes de RAM. Limites generosos, muito acima do uso real.
        if mem_kib > 1024 * 1024 {
            bail!("memória Argon2 absurda no header (>{0} MiB) — recusado", (1024 * 1024) / 1024);
        }
        if iterations > 100 {
            bail!("iterações Argon2 absurdas no header — recusado");
        }

        Ok(Self {
            salt,
            mem_kib,
            iterations,
            parallelism,
            cipher_id,
            compress_id,
            flags,
            nonce,
            ct_len,
            payload_len,
        })
    }
}

/// Calcula quantos bytes de padding aleatório anexar ao payload cifrado para
/// que o ciphertext final termine em múltiplo de `PAD_BLOCK`. Sempre adiciona
/// pelo menos um bloco, para que o tamanho nunca seja revelado com exatidão.
pub fn padding_for(len: u64) -> u64 {
    let rem = len % PAD_BLOCK;
    if rem == 0 {
        PAD_BLOCK
    } else {
        PAD_BLOCK - rem
    }
}

/// Tamanho total do plaintext que será cifrado (payload + padding).
pub fn padded_len(payload_len: u64) -> u64 {
    payload_len + padding_for(payload_len)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(test)]
    impl Header {
        /// Header válido para testes de interação (não requer senha).
        pub fn default_for_test() -> Self {
            Self {
                salt: [7u8; crypto::SALT_LEN],
                mem_kib: 1024,
                iterations: 1,
                parallelism: 1,
                cipher_id: 0,
                compress_id: 1,
                flags: FLAG_HAS_PADDING,
                nonce: [9u8; crypto::NONCE_LEN],
                ct_len: 32,
                payload_len: 16,
            }
        }
    }

    #[test]
    fn header_roundtrip() {
        let h = Header {
            salt: crypto::random_bytes(crypto::SALT_LEN).try_into().unwrap(),
            mem_kib: 65_536,
            iterations: 3,
            parallelism: 4,
            cipher_id: 0,
            compress_id: 1,
            flags: FLAG_HAS_PADDING,
            nonce: crypto::random_bytes(crypto::NONCE_LEN).try_into().unwrap(),
            ct_len: 123_456,
            payload_len: 100_000,
        };
        let ser = h.serialize();
        let parsed = Header::parse(&ser).unwrap();
        assert_eq!(parsed.salt, h.salt);
        assert_eq!(parsed.mem_kib, h.mem_kib);
        assert_eq!(parsed.iterations, h.iterations);
        assert_eq!(parsed.parallelism, h.parallelism);
        assert_eq!(parsed.cipher_id, h.cipher_id);
        assert_eq!(parsed.compress_id, h.compress_id);
        assert_eq!(parsed.flags, h.flags);
        assert_eq!(parsed.nonce, h.nonce);
        assert_eq!(parsed.ct_len, h.ct_len);
        assert_eq!(parsed.payload_len, h.payload_len);
    }

    #[test]
    fn magic_rejected() {
        let junk = [0u8; 64];
        assert!(Header::parse(&junk).is_err());
    }

    #[test]
    fn padding_rounds_to_block() {
        for len in [0u64, 1, 4095, 4096, 4097, 100_000] {
            let padded = padded_len(len);
            assert_eq!(padded % PAD_BLOCK, 0, "len {len}");
            assert!(padded > len);
        }
    }
}
