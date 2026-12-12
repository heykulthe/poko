//! Author tool: issue Poko supporter codes (unlock every outfit pack).
//!
//!   cargo run --example supporter -- keygen  [key file]   # once; prints the public key for src/supporter.rs
//!   cargo run --example supporter -- sign NAME [key file] # prints a code to send to a supporter
//!
//! The key file defaults to ~/.local/share/poko-supporter/private.key. Keep it
//! secret and backed up; it must never be committed. Codes are verified
//! offline by the app with the public key, so no server is needed.
use ed25519_dalek::{Signer, SigningKey};
use std::io::Read;

fn key_path(arg: Option<&String>) -> std::path::PathBuf {
    arg.map(std::path::PathBuf::from).unwrap_or_else(|| {
        std::path::PathBuf::from(std::env::var("HOME").expect("HOME")).join(".local/share/poko-supporter/private.key")
    })
}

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

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(|s| s.as_str()) {
        Some("keygen") => {
            let path = key_path(args.get(1));
            if path.exists() {
                eprintln!("{} already exists; not overwriting it", path.display());
                std::process::exit(1);
            }
            let mut seed = [0u8; 32];
            std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut seed)).expect("random bytes");
            let key = SigningKey::from_bytes(&seed);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            {
                use std::io::Write;
                use std::os::unix::fs::OpenOptionsExt;
                let mut f = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&path).unwrap();
                f.write_all(&seed).unwrap();
            }
            let pk = key.verifying_key().to_bytes();
            println!("private key: {} (keep it secret, back it up)", path.display());
            println!("public key for src/supporter.rs:\n{:?}", pk);
        }
        Some("sign") => {
            let name = args.get(1).expect("sign NAME");
            let path = key_path(args.get(2));
            let seed: [u8; 32] = std::fs::read(&path).expect("read key").try_into().expect("32-byte key");
            let key = SigningKey::from_bytes(&seed);
            let payload = format!("poko-supporter:1:{}", name.trim());
            let sig = key.sign(payload.as_bytes()).to_bytes();
            println!("POKO-{}.{}", b64url(payload.as_bytes()), b64url(&sig));
        }
        _ => eprintln!("usage: supporter keygen [file] | supporter sign NAME [file]"),
    }
}
