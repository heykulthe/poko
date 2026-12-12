//! Supporter codes: an offline, signed "thank you" that unlocks every outfit
//! pack at once. The author issues codes with `examples/supporter.rs`; the app
//! only holds the public key, so codes can't be forged and no server is needed.

use ed25519_dalek::{Signature, Verifier, VerifyingKey};

const PUBLIC_KEY: [u8; 32] = [177, 127, 218, 47, 29, 135, 113, 129, 255, 211, 199, 178, 169, 32, 99, 52, 62, 24, 204, 199, 103, 121, 28, 114, 92, 178, 59, 44, 158, 148, 239, 158];

fn b64url_decode(s: &str) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let (mut acc, mut bits) = (0u32, 0u32);
    for c in s.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'-' => 62,
            b'_' => 63,
            _ => return None,
        } as u32;
        acc = acc << 6 | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    Some(out)
}

/// The supporter's name if the code is genuine.
pub fn verify(code: &str) -> Option<String> {
    verify_with(code, &PUBLIC_KEY)
}

fn verify_with(code: &str, pk: &[u8; 32]) -> Option<String> {
    let rest = code.trim().strip_prefix("POKO-")?;
    let (p, s) = rest.split_once('.')?;
    let payload = b64url_decode(p)?;
    let sig: [u8; 64] = b64url_decode(s)?.try_into().ok()?;
    let key = VerifyingKey::from_bytes(pk).ok()?;
    key.verify(&payload, &Signature::from_bytes(&sig)).ok()?;
    let text = String::from_utf8(payload).ok()?;
    text.strip_prefix("poko-supporter:1:").map(|n| n.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};

    fn b64url(d: &[u8]) -> String {
        const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
        let mut o = String::new();
        for c in d.chunks(3) {
            let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
            o.push(T[(n >> 18) as usize & 63] as char);
            o.push(T[(n >> 12) as usize & 63] as char);
            if c.len() > 1 {
                o.push(T[(n >> 6) as usize & 63] as char);
            }
            if c.len() > 2 {
                o.push(T[n as usize & 63] as char);
            }
        }
        o
    }

    #[test]
    fn genuine_codes_verify_and_forgeries_dont() {
        let key = SigningKey::from_bytes(&[7u8; 32]);
        let pk = key.verifying_key().to_bytes();
        let payload = b"poko-supporter:1:Ada";
        let code = format!("POKO-{}.{}", b64url(payload), b64url(&key.sign(payload).to_bytes()));
        assert_eq!(verify_with(&code, &pk).as_deref(), Some("Ada"));
        // tampered name
        let forged = format!("POKO-{}.{}", b64url(b"poko-supporter:1:Eve"), code.split('.').nth(1).unwrap());
        assert!(verify_with(&forged, &pk).is_none());
        // a code from another key
        assert!(verify(&code).is_none());
        assert!(verify("POKO-nonsense").is_none());
    }
}
