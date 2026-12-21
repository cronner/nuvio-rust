use crate::{Result, StorageError};
use aes::cipher::{BlockModeDecrypt, BlockModeEncrypt, KeyInit, KeyIvInit, block_padding::Pkcs7};
use aes_gcm::{Aes128Gcm, Aes256Gcm, Nonce, aead::Aead};
use hmac::Hmac;
use pbkdf2::pbkdf2_hmac;
use rand::Rng;
use sha2::{Digest, Sha256, Sha384, Sha512};

/// Converts a checked byte slice to a fixed-size key or IV array.
fn fixed<const N: usize>(bytes: &[u8], name: &str) -> Result<[u8; N]> {
    bytes.try_into().map_err(|_| {
        StorageError::InvalidArgument(format!("{name} must be {N} bytes, got {}", bytes.len()))
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DigestAlgorithm {
    Sha256,
    Sha384,
    Sha512,
}

impl DigestAlgorithm {
    pub fn parse(name: &str) -> Result<Self> {
        match name.trim().to_ascii_uppercase().as_str() {
            "SHA-256" | "SHA256" => Ok(Self::Sha256),
            "SHA-384" | "SHA384" => Ok(Self::Sha384),
            "SHA-512" | "SHA512" => Ok(Self::Sha512),
            other => Err(StorageError::InvalidArgument(format!(
                "Unsupported digest algorithm: {other}"
            ))),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AesMode {
    Gcm,
    Cbc,
    Ecb,
}

impl AesMode {
    pub fn parse(mode: &str) -> Result<Self> {
        let up = mode.trim().to_ascii_uppercase();
        if up.contains("GCM") {
            Ok(Self::Gcm)
        } else if up.contains("CBC") {
            Ok(Self::Cbc)
        } else if up.contains("ECB") {
            Ok(Self::Ecb)
        } else {
            Err(StorageError::InvalidArgument(format!(
                "Unsupported AES mode: {mode}"
            )))
        }
    }
}

/// Equivalent to `ProfilePinCrypto.sha256Hex`.
pub fn sha256_hex(value: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(value.as_bytes());
    hex::encode(hasher.finalize())
}

/// Equivalent to `pluginGetRandomValues`.
pub fn get_random_values(len: usize) -> Vec<u8> {
    let mut buf = vec![0u8; len];
    rand::rng().fill_bytes(&mut buf);
    buf
}

/// Equivalent to `pluginDigest`.
pub fn digest(algorithm: DigestAlgorithm, data: &[u8]) -> Vec<u8> {
    match algorithm {
        DigestAlgorithm::Sha256 => Sha256::digest(data).to_vec(),
        DigestAlgorithm::Sha384 => Sha384::digest(data).to_vec(),
        DigestAlgorithm::Sha512 => Sha512::digest(data).to_vec(),
    }
}

/// Equivalent to `pluginPbkdf2`.
pub fn pbkdf2_derive(
    password: &[u8],
    salt: &[u8],
    iterations: u32,
    key_size_bits: usize,
    algorithm: DigestAlgorithm,
) -> Result<Vec<u8>> {
    if iterations == 0 {
        return Err(StorageError::InvalidArgument(
            "PBKDF2 iterations must be positive".into(),
        ));
    }
    if key_size_bits == 0 || !key_size_bits.is_multiple_of(8) {
        return Err(StorageError::InvalidArgument(
            "PBKDF2 key size must be a positive byte-aligned bit length".into(),
        ));
    }
    let mut out = vec![0u8; key_size_bits / 8];
    match algorithm {
        DigestAlgorithm::Sha256 => pbkdf2_hmac::<Sha256>(password, salt, iterations, &mut out),
        DigestAlgorithm::Sha384 => pbkdf2_hmac::<Sha384>(password, salt, iterations, &mut out),
        DigestAlgorithm::Sha512 => pbkdf2_hmac::<Sha512>(password, salt, iterations, &mut out),
    }
    Ok(out)
}

pub fn hmac_sign(algorithm: DigestAlgorithm, key: &[u8], data: &[u8]) -> Result<Vec<u8>> {
    use hmac::Mac;
    match algorithm {
        DigestAlgorithm::Sha256 => {
            let mut mac = <Hmac<Sha256> as KeyInit>::new_from_slice(key)
                .map_err(|e| StorageError::Crypto(e.to_string()))?;
            mac.update(data);
            Ok(mac.finalize().into_bytes().to_vec())
        }
        DigestAlgorithm::Sha384 => {
            let mut mac = <Hmac<Sha384> as KeyInit>::new_from_slice(key)
                .map_err(|e| StorageError::Crypto(e.to_string()))?;
            mac.update(data);
            Ok(mac.finalize().into_bytes().to_vec())
        }
        DigestAlgorithm::Sha512 => {
            let mut mac = <Hmac<Sha512> as KeyInit>::new_from_slice(key)
                .map_err(|e| StorageError::Crypto(e.to_string()))?;
            mac.update(data);
            Ok(mac.finalize().into_bytes().to_vec())
        }
    }
}

/// Equivalent to `pluginAesEncrypt`.
pub fn aes_encrypt(mode: AesMode, key: &[u8], iv: &[u8], data: &[u8]) -> Result<Vec<u8>> {
    match mode {
        AesMode::Gcm => {
            if iv.len() != 12 {
                return Err(StorageError::InvalidArgument(
                    "AES-GCM requires a 12-byte nonce/IV".into(),
                ));
            }
            let nonce = Nonce::try_from(iv).map_err(|_| {
                StorageError::InvalidArgument("AES-GCM requires a 12-byte nonce/IV".into())
            })?;
            match key.len() {
                16 => {
                    let cipher = Aes128Gcm::new_from_slice(key)
                        .map_err(|e| StorageError::Crypto(e.to_string()))?;
                    cipher
                        .encrypt(&nonce, data)
                        .map_err(|e| StorageError::Crypto(e.to_string()))
                }
                32 => {
                    let cipher = Aes256Gcm::new_from_slice(key)
                        .map_err(|e| StorageError::Crypto(e.to_string()))?;
                    cipher
                        .encrypt(&nonce, data)
                        .map_err(|e| StorageError::Crypto(e.to_string()))
                }
                len => Err(StorageError::InvalidArgument(format!(
                    "Unsupported AES-GCM key length: {len} bytes"
                ))),
            }
        }
        AesMode::Cbc => {
            if iv.len() != 16 {
                return Err(StorageError::InvalidArgument(
                    "AES-CBC requires a 16-byte IV".into(),
                ));
            }
            match key.len() {
                16 => Ok(cbc::Encryptor::<aes::Aes128>::new(
                    &fixed::<16>(key, "AES-128 key")?.into(),
                    &fixed::<16>(iv, "AES-CBC IV")?.into(),
                )
                .encrypt_padded_vec::<Pkcs7>(data)),
                24 => Ok(cbc::Encryptor::<aes::Aes192>::new(
                    &fixed::<24>(key, "AES-192 key")?.into(),
                    &fixed::<16>(iv, "AES-CBC IV")?.into(),
                )
                .encrypt_padded_vec::<Pkcs7>(data)),
                32 => Ok(cbc::Encryptor::<aes::Aes256>::new(
                    &fixed::<32>(key, "AES-256 key")?.into(),
                    &fixed::<16>(iv, "AES-CBC IV")?.into(),
                )
                .encrypt_padded_vec::<Pkcs7>(data)),
                len => Err(StorageError::InvalidArgument(format!(
                    "Unsupported AES-CBC key length: {len} bytes"
                ))),
            }
        }
        AesMode::Ecb => match key.len() {
            16 => Ok(ecb::Encryptor::<aes::Aes128>::new(&fixed::<16>(key, "AES-128 key")?.into())
                .encrypt_padded_vec::<Pkcs7>(data)),
            24 => Ok(ecb::Encryptor::<aes::Aes192>::new(&fixed::<24>(key, "AES-192 key")?.into())
                .encrypt_padded_vec::<Pkcs7>(data)),
            32 => Ok(ecb::Encryptor::<aes::Aes256>::new(&fixed::<32>(key, "AES-256 key")?.into())
                .encrypt_padded_vec::<Pkcs7>(data)),
            len => Err(StorageError::InvalidArgument(format!(
                "Unsupported AES-ECB key length: {len} bytes"
            ))),
        },
    }
}

/// Equivalent to `pluginAesDecrypt`.
pub fn aes_decrypt(mode: AesMode, key: &[u8], iv: &[u8], data: &[u8]) -> Result<Vec<u8>> {
    match mode {
        AesMode::Gcm => {
            if iv.len() != 12 {
                return Err(StorageError::InvalidArgument(
                    "AES-GCM requires a 12-byte nonce/IV".into(),
                ));
            }
            let nonce = Nonce::try_from(iv).map_err(|_| {
                StorageError::InvalidArgument("AES-GCM requires a 12-byte nonce/IV".into())
            })?;
            match key.len() {
                16 => {
                    let cipher = Aes128Gcm::new_from_slice(key)
                        .map_err(|e| StorageError::Crypto(e.to_string()))?;
                    cipher
                        .decrypt(&nonce, data)
                        .map_err(|e| StorageError::Crypto(e.to_string()))
                }
                32 => {
                    let cipher = Aes256Gcm::new_from_slice(key)
                        .map_err(|e| StorageError::Crypto(e.to_string()))?;
                    cipher
                        .decrypt(&nonce, data)
                        .map_err(|e| StorageError::Crypto(e.to_string()))
                }
                len => Err(StorageError::InvalidArgument(format!(
                    "Unsupported AES-GCM key length: {len} bytes"
                ))),
            }
        }
        AesMode::Cbc => {
            if iv.len() != 16 {
                return Err(StorageError::InvalidArgument(
                    "AES-CBC requires a 16-byte IV".into(),
                ));
            }
            match key.len() {
                16 => cbc::Decryptor::<aes::Aes128>::new(
                    &fixed::<16>(key, "AES-128 key")?.into(),
                    &fixed::<16>(iv, "AES-CBC IV")?.into(),
                )
                .decrypt_padded_vec::<Pkcs7>(data)
                .map_err(|e| StorageError::Crypto(e.to_string())),
                24 => cbc::Decryptor::<aes::Aes192>::new(
                    &fixed::<24>(key, "AES-192 key")?.into(),
                    &fixed::<16>(iv, "AES-CBC IV")?.into(),
                )
                .decrypt_padded_vec::<Pkcs7>(data)
                .map_err(|e| StorageError::Crypto(e.to_string())),
                32 => cbc::Decryptor::<aes::Aes256>::new(
                    &fixed::<32>(key, "AES-256 key")?.into(),
                    &fixed::<16>(iv, "AES-CBC IV")?.into(),
                )
                .decrypt_padded_vec::<Pkcs7>(data)
                .map_err(|e| StorageError::Crypto(e.to_string())),
                len => Err(StorageError::InvalidArgument(format!(
                    "Unsupported AES-CBC key length: {len} bytes"
                ))),
            }
        }
        AesMode::Ecb => match key.len() {
            16 => ecb::Decryptor::<aes::Aes128>::new(&fixed::<16>(key, "AES-128 key")?.into())
                .decrypt_padded_vec::<Pkcs7>(data)
                .map_err(|e| StorageError::Crypto(e.to_string())),
            24 => ecb::Decryptor::<aes::Aes192>::new(&fixed::<24>(key, "AES-192 key")?.into())
                .decrypt_padded_vec::<Pkcs7>(data)
                .map_err(|e| StorageError::Crypto(e.to_string())),
            32 => ecb::Decryptor::<aes::Aes256>::new(&fixed::<32>(key, "AES-256 key")?.into())
                .decrypt_padded_vec::<Pkcs7>(data)
                .map_err(|e| StorageError::Crypto(e.to_string())),
            len => Err(StorageError::InvalidArgument(format!(
                "Unsupported AES-ECB key length: {len} bytes"
            ))),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_and_aes_roundtrip() {
        assert_eq!(
            sha256_hex("1234"),
            "03ac674216f3e15c761ee1a5e255f067953623c8b388b4459e13f978d7c846f4"
        );
        let key = [7u8; 32];
        let iv = [3u8; 12];
        let pt = b"nuvio-secret-payload";
        let ct = aes_encrypt(AesMode::Gcm, &key, &iv, pt).unwrap();
        let dec = aes_decrypt(AesMode::Gcm, &key, &iv, &ct).unwrap();
        assert_eq!(dec, pt);

        let iv_cbc = [5u8; 16];
        let ct_cbc = aes_encrypt(AesMode::Cbc, &key, &iv_cbc, pt).unwrap();
        let dec_cbc = aes_decrypt(AesMode::Cbc, &key, &iv_cbc, &ct_cbc).unwrap();
        assert_eq!(dec_cbc, pt);
    }

    #[test]
    fn pbkdf2_matches_expected_length() {
        let out = pbkdf2_derive(b"pass", b"salt", 1000, 256, DigestAlgorithm::Sha256).unwrap();
        assert_eq!(out.len(), 32);
    }

    #[test]
    fn aes_ecb_matches_nist_vector_and_roundtrips() {
        // NIST SP 800-38A, F.1.1 ECB-AES128 (first block).
        let key = hex::decode("2b7e151628aed2a6abf7158809cf4f3c").unwrap();
        let pt = hex::decode("6bc1bee22e409f96e93d7e117393172a").unwrap();
        let ct = aes_encrypt(AesMode::Ecb, &key, &[], &pt).unwrap();
        assert_eq!(
            hex::encode(&ct[..16]),
            "3ad77bb40d7a3660a89ecaf32466ef97"
        );
        // PKCS7 adds one full padding block to a 16-byte input.
        assert_eq!(ct.len(), 32);
        assert_eq!(aes_decrypt(AesMode::Ecb, &key, &[], &ct).unwrap(), pt);
    }

    #[test]
    fn hmac_matches_rfc4231_and_pbkdf2_vector() {
        // RFC 4231, test case 1 (HMAC-SHA-256).
        let key = [0x0bu8; 20];
        let mac = hmac_sign(DigestAlgorithm::Sha256, &key, b"Hi There").unwrap();
        assert_eq!(
            hex::encode(mac),
            "b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7"
        );
        // PBKDF2-HMAC-SHA256, password "password", salt "salt", c=1, dkLen=32.
        let dk = pbkdf2_derive(b"password", b"salt", 1, 256, DigestAlgorithm::Sha256).unwrap();
        assert_eq!(
            hex::encode(dk),
            "120fb6cffcf8b32c43e7225256c4f837a86548c92ccc35480805987cb70be17b"
        );
    }
}
