//! Windows' own cryptography, for the sign-in of `crate::web`: chance, SHA-256, and a file only this
//! Windows user can read (DPAPI).

use anyhow::{Result, bail};
use windows_sys::Win32::Foundation::LocalFree;
use windows_sys::Win32::Security::Cryptography::{
    BCRYPT_SHA256_ALG_HANDLE, BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptGenRandom, BCryptHash, CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN,
    CryptProtectData, CryptUnprotectData,
};

/// `n` bytes of chance, as text.
pub fn random(n: usize) -> Result<String> {
    let mut b = vec![0u8; n];
    // SAFETY: a buffer of the length named; the system's own generator needs no handle.
    let status = unsafe { BCryptGenRandom(std::ptr::null_mut(), b.as_mut_ptr(), n as u32, BCRYPT_USE_SYSTEM_PREFERRED_RNG) };
    if status != 0 {
        bail!("Windows gave no random bytes ({status:#x})");
    }
    Ok(base64url(&b))
}

pub fn sha256(data: &[u8]) -> Result<[u8; 32]> {
    let mut out = [0u8; 32];
    // SAFETY: Windows' handle for this kind of hash; buffers of the lengths named.
    let status = unsafe {
        BCryptHash(BCRYPT_SHA256_ALG_HANDLE, std::ptr::null(), 0, data.as_ptr(), data.len() as u32, out.as_mut_ptr(), 32)
    };
    if status != 0 {
        bail!("Windows made no hash ({status:#x})");
    }
    Ok(out)
}

/// Base64 for addresses, without padding.
pub fn base64url(b: &[u8]) -> String {
    const DIGITS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut s = String::with_capacity(b.len().div_ceil(3) * 4);
    for c in b.chunks(3) {
        let v = c.iter().fold(0u32, |v, &x| v << 8 | u32::from(x)) << (8 * (3 - c.len()));
        (0..=c.len()).for_each(|i| s.push(char::from(DIGITS[(v >> (18 - 6 * i)) as usize & 63])));
    }
    s
}

/// `data` encrypted for this Windows user.
pub fn shut(data: &[u8]) -> Result<Vec<u8>> {
    protect(data, true)
}

pub fn open(data: &[u8]) -> Result<Vec<u8>> {
    protect(data, false)
}

fn protect(data: &[u8], shut: bool) -> Result<Vec<u8>> {
    let from = CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr().cast_mut() };
    let mut to = CRYPT_INTEGER_BLOB { cbData: 0, pbData: std::ptr::null_mut() };
    // SAFETY: `from` is only read; `to` is Windows' own memory, copied and freed here.
    unsafe {
        let (none, no) = (std::ptr::null(), std::ptr::null());
        let ok = if shut {
            CryptProtectData(&from, none, no, std::ptr::null(), std::ptr::null(), CRYPTPROTECT_UI_FORBIDDEN, &mut to)
        } else {
            CryptUnprotectData(&from, std::ptr::null_mut(), no, std::ptr::null(), std::ptr::null(), CRYPTPROTECT_UI_FORBIDDEN, &mut to)
        };
        if ok == 0 {
            bail!("Windows did not {} it: {}", if shut { "encrypt" } else { "decrypt" }, std::io::Error::last_os_error());
        }
        let out = std::slice::from_raw_parts(to.pbData, to.cbData as usize).to_vec();
        LocalFree(to.pbData.cast());
        Ok(out)
    }
}

/// Writes `file` whole or not at all: a game ended meanwhile leaves the one before.
pub fn write(file: &std::path::Path, what: &[u8]) -> std::io::Result<()> {
    let part = file.with_extension("part");
    std::fs::write(&part, what)?;
    std::fs::rename(&part, file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hash_and_its_text_are_the_standards() {
        // RFC 7636, appendix B.
        let hash = sha256(b"dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk").unwrap();
        assert_eq!(base64url(&hash), "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
        assert_eq!((base64url(b""), base64url(b"f"), base64url(b"fo"), base64url(b"foo")), (String::new(), "Zg".into(), "Zm8".into(), "Zm9v".into()));
    }

    #[test]
    fn what_is_shut_opens_again() {
        let shut_up = shut(b"id\nsecret").unwrap();
        assert!(!shut_up.windows(6).any(|w| w == b"secret"));
        assert_eq!(open(&shut_up).unwrap(), b"id\nsecret");
        assert!(open(b"rubbish").is_err());
        let (a, b) = (random(48).unwrap(), random(48).unwrap());
        assert!(a.len() == 64 && a != b);
    }
}
