//! Secrets: random tokens and codes from the OS, constant-time compare.

use std::io::Read;

/// Random bytes from the OS. Fails closed: no randomness, no secret.
pub fn random_bytes(n: usize) -> std::io::Result<Vec<u8>> {
    let mut buf = vec![0u8; n];
    std::fs::File::open("/dev/urandom")?.read_exact(&mut buf)?;
    Ok(buf)
}

pub fn random_hex(n: usize) -> std::io::Result<String> {
    Ok(random_bytes(n)?.iter().map(|b| format!("{:02x}", b)).collect())
}

/// A code of `digits` decimal digits, without modulo bias.
pub fn random_code(digits: u32) -> std::io::Result<String> {
    let modulus = 10u64.pow(digits);
    let limit = u64::MAX - (u64::MAX % modulus);
    loop {
        let b = random_bytes(8)?;
        let v = u64::from_le_bytes(b.try_into().expect("8 bytes"));
        if v < limit {
            return Ok(format!("{:0width$}", v % modulus, width = digits as usize));
        }
    }
}

pub fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut d = 0u8;
    for (x, y) in a.iter().zip(b) {
        d |= x ^ y;
    }
    d == 0
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn codes_and_tokens() {
        let c = random_code(6).unwrap();
        assert_eq!(c.len(), 6);
        assert!(c.bytes().all(|b| b.is_ascii_digit()));
        assert_ne!(random_hex(16).unwrap(), random_hex(16).unwrap());
        assert!(ct_eq(b"abc", b"abc"));
        assert!(!ct_eq(b"abc", b"abd"));
        assert!(!ct_eq(b"abc", b"ab"));
    }
}
