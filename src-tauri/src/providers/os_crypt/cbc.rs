//! Chromium's `os_crypt` on Linux and macOS, which Electron's safeStorage (and
//! so Cursor) uses: AES-128-CBC with an IV of 16 spaces and PKCS#7, under a key
//! that is PBKDF2-HMAC-SHA1 of a password with salt `saltysalt`. One round on
//! Linux, 1003 on macOS. Decrypt only: Tokai never writes these sign-ins.

use aes::cipher::{block_padding::Pkcs7, BlockDecryptMut, KeyIvInit};
use hmac::{Hmac, Mac};

/// The text in `body` (after the `v10`/`v11` marker): a token, or JSON
/// such as the Claude app's token cache. None for a wrong password or a
/// damaged payload.
pub(super) fn decrypt(password: &[u8], rounds: u32, body: &[u8]) -> Option<String> {
    if body.is_empty() || !body.len().is_multiple_of(16) {
        return None;
    }
    let mut buf = body.to_vec();
    let plain = cbc::Decryptor::<aes::Aes128>::new(&key(password, rounds).into(), &IV.into())
        .decrypt_padded_mut::<Pkcs7>(&mut buf)
        .ok()?;
    let text = std::str::from_utf8(plain).ok()?.trim();
    // A wrong key passes the padding check about once in 256 tries; what
    // these apps store is text without control characters, which random
    // bytes almost never are.
    (!text.is_empty() && !text.chars().any(char::is_control)).then(|| text.to_string())
}

const IV: [u8; 16] = [b' '; 16];

/// PBKDF2-HMAC-SHA1 with salt `saltysalt`, 16 bytes: the first block only,
/// U1 = HMAC(password, salt || 1), each next U the HMAC of the last, all XORed.
fn key(password: &[u8], rounds: u32) -> [u8; 16] {
    let mut key = [0u8; 16];
    // HMAC takes a key of any length, so this never fails.
    let Ok(mac) = Hmac::<sha1::Sha1>::new_from_slice(password) else {
        return key;
    };
    let mut block = mac.clone();
    block.update(b"saltysalt\x00\x00\x00\x01");
    let mut u = block.finalize().into_bytes();
    let mut sum = u;
    for _ in 1..rounds {
        let mut next = mac.clone();
        next.update(&u);
        u = next.finalize().into_bytes();
        sum.iter_mut().zip(u.iter()).for_each(|(s, b)| *s ^= b);
    }
    key.copy_from_slice(&sum[..16]);
    key
}

#[cfg(test)]
pub(super) fn seal(password: &[u8], rounds: u32, token: &str) -> Vec<u8> {
    use aes::cipher::BlockEncryptMut;
    let mut buf = vec![0u8; token.len() + 16];
    buf[..token.len()].copy_from_slice(token.as_bytes());
    let sealed = cbc::Encryptor::<aes::Aes128>::new(&key(password, rounds).into(), &IV.into())
        .encrypt_padded_mut::<Pkcs7>(&mut buf, token.len())
        .unwrap()
        .len();
    buf.truncate(sealed);
    buf
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(text: &str) -> Vec<u8> {
        (0..text.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
            .collect()
    }

    /// Ciphertexts made by Node's `crypto` (PBKDF2 and AES from OpenSSL), an
    /// implementation independent of this one.
    #[test]
    fn decrypts_ciphertexts_made_elsewhere() {
        // Linux v10: Chromium's fixed password, one round.
        let linux = hex("b20596ec81cb8f6e056eb1927d543e8ba3d08063710991dcf2d7fea93bd6968c");
        assert_eq!(
            decrypt(b"peanuts", 1, &linux).as_deref(),
            Some("eyJ.token-abc_123")
        );
        // macOS v10: a Keychain password, 1003 rounds.
        let mac = hex("58d9906766b428305414ec904f80a70fabf290df281a08159b37b7890bf8d38a");
        assert_eq!(
            decrypt(b"dGVzdCBzYWZlIHN0b3JhZ2U=", 1003, &mac).as_deref(),
            Some("eyJ.mac-token_42")
        );
        assert_eq!(
            decrypt(b"dGVzdCBzYWZlIHN0b3JhZ2U=", 1, &mac),
            None,
            "rounds matter"
        );
    }

    #[test]
    fn needs_the_right_password_and_a_whole_payload() {
        let sealed = seal(b"keyring secret", 1, "eyJ.header.sig");
        assert_eq!(
            decrypt(b"keyring secret", 1, &sealed).as_deref(),
            Some("eyJ.header.sig")
        );
        assert_eq!(decrypt(b"another one", 1, &sealed), None, "wrong password");
        assert_eq!(
            decrypt(b"keyring secret", 1, &sealed[..15]),
            None,
            "cut short"
        );
        assert_eq!(decrypt(b"keyring secret", 1, &[]), None, "empty");
        // Text with control bytes (what a wrong key yields) is refused;
        // spaces are fine: the Claude app stores JSON.
        assert_eq!(decrypt(b"k", 1, &seal(b"k", 1, "a\u{1}b")), None);
        assert_eq!(
            decrypt(b"k", 1, &seal(b"k", 1, r#"{"a": "b c"}"#)).as_deref(),
            Some(r#"{"a": "b c"}"#)
        );
    }
}
