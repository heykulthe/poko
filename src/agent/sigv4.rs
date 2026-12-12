//! AWS Signature Version 4 (for Bedrock with AWS credentials), and finding
//! those credentials the way the AWS CLI does.

use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};

#[derive(Clone, Debug, Default)]
pub struct Creds {
    pub key_id: String,
    pub secret: String,
    pub token: Option<String>,
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn hmac(key: &[u8], data: &[u8]) -> Vec<u8> {
    let mut m = Hmac::<Sha256>::new_from_slice(key).expect("hmac key");
    m.update(data);
    m.finalize().into_bytes().to_vec()
}

fn uri_encode(s: &str, keep_slash: bool) -> String {
    let mut o = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => o.push(b as char),
            b'/' if keep_slash => o.push('/'),
            _ => o.push_str(&format!("%{b:02X}")),
        }
    }
    o
}

/// SigV4 headers (`x-amz-date`, `authorization`, `x-amz-security-token`) for a request.
pub fn sign(method: &str, url: &str, body: &[u8], c: &Creds, region: &str, service: &str, _other: &[(String, String)]) -> Vec<(String, String)> {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    let (y, mo, d) = crate::utils::civil(now.div_euclid(86400));
    let s = now.rem_euclid(86400);
    let amz = format!("{y:04}{mo:02}{d:02}T{:02}{:02}{:02}Z", s / 3600, s / 60 % 60, s % 60);
    let mut sign_hdrs = vec![("content-type".to_string(), "application/json".to_string())];
    if let Some(t) = &c.token {
        sign_hdrs.push(("x-amz-security-token".into(), t.clone()));
    }
    let auth = authorization(method, url, body, c, region, service, &amz, &sign_hdrs);
    let mut out = vec![("x-amz-date".to_string(), amz), ("authorization".to_string(), auth)];
    if let Some(t) = &c.token {
        out.push(("x-amz-security-token".into(), t.clone()));
    }
    out
}

/// The Authorization header for a request at a fixed time (`amz` = YYYYMMDDTHHMMSSZ).
/// `headers` are signed in addition to `host` and `x-amz-date`.
#[allow(clippy::too_many_arguments)]
pub fn authorization(method: &str, url: &str, body: &[u8], c: &Creds, region: &str, service: &str, amz: &str, headers: &[(String, String)]) -> String {
    let rest = url.split_once("://").map(|x| x.1).unwrap_or(url);
    let (host, path_q) = rest.split_once('/').map(|(h, p)| (h, format!("/{p}"))).unwrap_or((rest, "/".into()));
    let (path, query) = path_q.split_once('?').unwrap_or((&path_q, ""));
    let mut q: Vec<(String, String)> = query
        .split('&')
        .filter(|p| !p.is_empty())
        .map(|p| {
            let (k, v) = p.split_once('=').unwrap_or((p, ""));
            (uri_encode(k, false), uri_encode(v, false))
        })
        .collect();
    q.sort();
    let cq = q.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join("&");
    let mut hs: Vec<(String, String)> = headers.iter().map(|(k, v)| (k.to_lowercase(), v.trim().to_string())).collect();
    hs.push(("host".into(), host.to_string()));
    hs.push(("x-amz-date".into(), amz.to_string()));
    hs.sort();
    let canon_h: String = hs.iter().map(|(k, v)| format!("{k}:{v}\n")).collect();
    let signed: String = hs.iter().map(|(k, _)| k.as_str()).collect::<Vec<_>>().join(";");
    let creq = format!("{method}\n{}\n{cq}\n{canon_h}\n{signed}\n{}", uri_encode(path, true), hex(&Sha256::digest(body)));
    let date = &amz[..8];
    let scope = format!("{date}/{region}/{service}/aws4_request");
    let sts = format!("AWS4-HMAC-SHA256\n{amz}\n{scope}\n{}", hex(&Sha256::digest(creq.as_bytes())));
    let key = signing_key(&c.secret, date, region, service);
    let sig = hex(&hmac(&key, sts.as_bytes()));
    format!("AWS4-HMAC-SHA256 Credential={}/{scope}, SignedHeaders={signed}, Signature={sig}", c.key_id)
}

fn signing_key(secret: &str, date: &str, region: &str, service: &str) -> Vec<u8> {
    let k = hmac(format!("AWS4{secret}").as_bytes(), date.as_bytes());
    let k = hmac(&k, region.as_bytes());
    let k = hmac(&k, service.as_bytes());
    hmac(&k, b"aws4_request")
}

/// AWS credentials like the AWS CLI finds them: env vars, then the profile
/// in ~/.aws/credentials (AWS_PROFILE or `default`), then `aws configure
/// export-credentials` (covers SSO and assumed roles) if the CLI is installed.
pub fn find_creds(profile: Option<&str>) -> Option<Creds> {
    find_creds_ex(profile, true)
}

/// `allow_cli = false` never runs the AWS CLI (fast; for the UI).
pub fn find_creds_ex(profile: Option<&str>, allow_cli: bool) -> Option<Creds> {
    if let (Ok(k), Ok(s)) = (std::env::var("AWS_ACCESS_KEY_ID"), std::env::var("AWS_SECRET_ACCESS_KEY")) {
        if !k.is_empty() && !s.is_empty() {
            return Some(Creds { key_id: k, secret: s, token: std::env::var("AWS_SESSION_TOKEN").ok().filter(|t| !t.is_empty()) });
        }
    }
    let prof = profile.map(String::from).or_else(|| std::env::var("AWS_PROFILE").ok()).unwrap_or_else(|| "default".into());
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"))?;
    let path = std::env::var_os("AWS_SHARED_CREDENTIALS_FILE").map(std::path::PathBuf::from).unwrap_or_else(|| std::path::Path::new(&home).join(".aws/credentials"));
    if let Ok(text) = std::fs::read_to_string(path) {
        let mut cur = String::new();
        let mut c = Creds::default();
        for line in text.lines() {
            let l = line.trim();
            if l.starts_with('[') {
                cur = l.trim_matches(['[', ']']).trim().to_string();
            } else if cur == prof {
                if let Some((k, v)) = l.split_once('=') {
                    match k.trim() {
                        "aws_access_key_id" => c.key_id = v.trim().into(),
                        "aws_secret_access_key" => c.secret = v.trim().into(),
                        "aws_session_token" => c.token = Some(v.trim().into()),
                        _ => {}
                    }
                }
            }
        }
        if !c.key_id.is_empty() && !c.secret.is_empty() {
            return Some(c);
        }
    }
    if !allow_cli {
        return None;
    }
    // `aws login` / SSO / roles: ask the CLI (≈0.4 s), then reuse for a while
    static CACHE: std::sync::Mutex<Option<(std::time::Instant, String, Creds)>> = std::sync::Mutex::new(None);
    if let Some((at, p, c)) = CACHE.lock().unwrap().as_ref() {
        if *p == prof && at.elapsed().as_secs() < 10 * 60 {
            return Some(c.clone());
        }
    }
    let out = std::process::Command::new("aws").args(["configure", "export-credentials", "--profile", &prof, "--format", "process"]).output().ok()?;
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).ok()?;
    let c = Creds {
        key_id: v["AccessKeyId"].as_str()?.into(),
        secret: v["SecretAccessKey"].as_str()?.into(),
        token: v["SessionToken"].as_str().map(String::from),
    };
    *CACHE.lock().unwrap() = Some((std::time::Instant::now(), prof, c.clone()));
    Some(c)
}

/// The `~/.aws/config` section for a profile, as key/value pairs.
fn profile_section(profile: Option<&str>) -> Vec<(String, String)> {
    let prof = profile.map(String::from).or_else(|| std::env::var("AWS_PROFILE").ok()).unwrap_or_else(|| "default".into());
    let Some(home) = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")) else { return Vec::new() };
    let path = std::env::var_os("AWS_CONFIG_FILE").map(std::path::PathBuf::from).unwrap_or_else(|| std::path::Path::new(&home).join(".aws/config"));
    let Ok(text) = std::fs::read_to_string(path) else { return Vec::new() };
    let want = if prof == "default" { "default".to_string() } else { format!("profile {prof}") };
    let (mut cur, mut out) = (String::new(), Vec::new());
    for line in text.lines() {
        let l = line.trim();
        if l.starts_with('[') {
            cur = l.trim_matches(['[', ']']).trim().to_string();
        } else if cur == want {
            if let Some((k, v)) = l.split_once('=') {
                out.push((k.trim().to_string(), v.trim().to_string()));
            }
        }
    }
    out
}

/// The profile gets credentials through the AWS CLI (`aws login`, SSO, a role,
/// a credential process): no file to read, but they'll be there when asked.
pub fn profile_signs_in(profile: Option<&str>) -> bool {
    profile_section(profile)
        .iter()
        .any(|(k, _)| matches!(k.as_str(), "login_session" | "sso_session" | "sso_start_url" | "credential_process" | "role_arn" | "web_identity_token_file"))
}

/// The profile's default region, if set.
pub fn profile_region(profile: Option<&str>) -> Option<String> {
    std::env::var("AWS_REGION")
        .ok()
        .or_else(|| std::env::var("AWS_DEFAULT_REGION").ok())
        .filter(|r| !r.is_empty())
        .or_else(|| profile_section(profile).into_iter().find(|(k, _)| k == "region").map(|(_, v)| v))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The worked example from the AWS SigV4 documentation (IAM ListUsers).
    #[test]
    fn aws_documentation_example() {
        let c = Creds { key_id: "AKIDEXAMPLE".into(), secret: "wJalrXUtnFEMI/K7MDENG+bPxRfiCYEXAMPLEKEY".into(), token: None };
        assert_eq!(hex(&signing_key(&c.secret, "20150830", "us-east-1", "iam")), "c4afb1cc5771d871763a393e44b703571b55cc28424d1a5e86da6ed3c154a4b9");
        let auth = authorization(
            "GET",
            "https://iam.amazonaws.com/?Action=ListUsers&Version=2010-05-08",
            b"",
            &c,
            "us-east-1",
            "iam",
            "20150830T123600Z",
            &[("Content-Type".into(), "application/x-www-form-urlencoded; charset=utf-8".into())],
        );
        assert_eq!(
            auth,
            "AWS4-HMAC-SHA256 Credential=AKIDEXAMPLE/20150830/us-east-1/iam/aws4_request, SignedHeaders=content-type;host;x-amz-date, Signature=5d672d79c15b13162d9279b0855cfba6789a8edb4c82c400e06b5924a6f2b5d7"
        );
    }
}

#[cfg(test)]
mod probe {
    /// `cargo test --release creds_probe -- --ignored --nocapture`: does Poko find AWS creds here?
    #[test]
    #[ignore]
    fn creds_probe() {
        let t = std::time::Instant::now();
        match super::find_creds(None) {
            Some(c) => println!("found {}… session={} in {:?}", &c.key_id[..4.min(c.key_id.len())], c.token.is_some(), t.elapsed()),
            None => println!("no creds ({:?})", t.elapsed()),
        }
    }
}
