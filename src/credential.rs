use std::fmt;
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::Path;

use thiserror::Error;

use crate::cli::AuthArgs;

#[derive(Clone)]
pub struct Credential {
    authentication: Authentication,
    domain: Option<String>,
    local_auth: bool,
    kerberos: bool,
    kdc_host: Option<String>,
}

#[derive(Clone)]
enum Authentication {
    Anonymous,
    Password { username: String, password: String },
    NtlmHash { username: String, hash: String },
    AesKey { username: String, key: String },
    Kcache { username: String },
}

#[derive(Debug, Error)]
pub enum CredentialError {
    #[error("a username requires --password, --hash, --aes-key, or --use-kcache")]
    MissingSecret,
    #[error("invalid NT or LM:NT hash")]
    InvalidHash,
    #[error("AES keys must contain 32 or 64 hexadecimal characters")]
    InvalidAesKey,
    #[error("--kdc-host requires Kerberos, AES, or credential-cache authentication")]
    UnexpectedKdc,
    #[error("invalid credential on line {line} of {path}: {reason}")]
    InvalidLine {
        path: String,
        line: usize,
        reason: String,
    },
    #[error("no credentials found in {0}")]
    EmptyFile(String),
    #[error("cannot read credentials from {path}: {source}")]
    Io {
        path: String,
        #[source]
        source: std::io::Error,
    },
}

impl Credential {
    pub fn anonymous() -> Self {
        Self {
            authentication: Authentication::Anonymous,
            domain: None,
            local_auth: false,
            kerberos: false,
            kdc_host: None,
        }
    }

    pub fn username(&self) -> &str {
        match &self.authentication {
            Authentication::Anonymous => "",
            Authentication::Password { username, .. }
            | Authentication::NtlmHash { username, .. }
            | Authentication::AesKey { username, .. }
            | Authentication::Kcache { username } => username,
        }
    }

    pub const fn kind(&self) -> &'static str {
        match &self.authentication {
            Authentication::Anonymous => "anonymous",
            Authentication::Password { .. } => "password",
            Authentication::NtlmHash { .. } => "ntlm-hash",
            Authentication::AesKey { .. } => "aes-key",
            Authentication::Kcache { .. } => "kcache",
        }
    }

    pub fn auth_args(&self) -> Vec<String> {
        let mut args = Vec::new();
        match &self.authentication {
            Authentication::Anonymous => {
                args.extend(["-u".into(), String::new(), "-p".into(), String::new()]);
            }
            Authentication::Password { username, password } => {
                args.extend(["-u".into(), username.clone(), "-p".into(), password.clone()]);
            }
            Authentication::NtlmHash { username, hash } => {
                args.extend(["-u".into(), username.clone(), "-H".into(), hash.clone()]);
            }
            Authentication::AesKey { username, key } => {
                args.extend([
                    "-u".into(),
                    username.clone(),
                    "--aesKey".into(),
                    key.clone(),
                ]);
            }
            Authentication::Kcache { username } => {
                args.extend(["-u".into(), username.clone(), "--use-kcache".into()]);
            }
        }
        if let Some(domain) = &self.domain {
            args.extend(["-d".into(), domain.clone()]);
        }
        if self.kerberos {
            args.push("-k".into());
        }
        if let Some(kdc_host) = &self.kdc_host {
            args.extend(["--kdcHost".into(), kdc_host.clone()]);
        }
        if self.local_auth {
            args.push("--local-auth".into());
        }
        args
    }

    pub fn redact_text(&self, text: &str) -> String {
        let secret = match &self.authentication {
            Authentication::Password { password, .. } => Some(password),
            Authentication::NtlmHash { hash, .. } => Some(hash),
            Authentication::AesKey { key, .. } => Some(key),
            Authentication::Anonymous | Authentication::Kcache { .. } => None,
        };
        match secret {
            Some(secret) if !secret.is_empty() => text.replace(secret.as_str(), "[REDACTED]"),
            _ => text.to_owned(),
        }
    }
}

impl fmt::Debug for Credential {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Credential")
            .field("username", &self.username())
            .field("authentication", &self.kind())
            .field("domain", &self.domain)
            .field("local_auth", &self.local_auth)
            .field("kerberos", &self.kerberos)
            .field("kdc_host", &self.kdc_host)
            .finish_non_exhaustive()
    }
}

pub fn load_credentials(args: &AuthArgs) -> Result<Vec<Credential>, CredentialError> {
    if args.kdc_host.is_some() && !(args.kerberos || args.use_kcache || args.aes_key.is_some()) {
        return Err(CredentialError::UnexpectedKdc);
    }

    let mut credentials = if let Some(path) = &args.credentials {
        parse_credential_file(path)?
    } else if args.use_kcache {
        vec![Credential {
            authentication: Authentication::Kcache {
                username: args.user.clone().unwrap_or_default(),
            },
            domain: None,
            local_auth: false,
            kerberos: args.kerberos,
            kdc_host: None,
        }]
    } else if let Some(username) = &args.user {
        let username = validated_username(username)?;
        let authentication = if let Some(password) = &args.password {
            Authentication::Password {
                username,
                password: password.clone(),
            }
        } else if let Some(hash) = &args.hash {
            if !valid_ntlm_hash(hash) {
                return Err(CredentialError::InvalidHash);
            }
            Authentication::NtlmHash {
                username,
                hash: hash.clone(),
            }
        } else if let Some(key) = &args.aes_key {
            if !valid_aes_key(key) {
                return Err(CredentialError::InvalidAesKey);
            }
            Authentication::AesKey {
                username,
                key: key.clone(),
            }
        } else {
            return Err(CredentialError::MissingSecret);
        };
        vec![Credential {
            authentication,
            domain: None,
            local_auth: false,
            kerberos: false,
            kdc_host: None,
        }]
    } else {
        vec![Credential::anonymous()]
    };

    for credential in &mut credentials {
        credential.domain = args.domain.clone();
        credential.local_auth = args.local_auth;
        credential.kerberos = args.kerberos;
        credential.kdc_host = args.kdc_host.clone();
    }
    Ok(credentials)
}

pub fn parse_credential_file(path: &Path) -> Result<Vec<Credential>, CredentialError> {
    let display_path = path.display().to_string();
    let file = File::open(path).map_err(|source| CredentialError::Io {
        path: display_path.clone(),
        source,
    })?;
    let mut credentials = Vec::new();
    for (index, line) in BufReader::new(file).lines().enumerate() {
        let line_number = index + 1;
        let line = line.map_err(|source| CredentialError::Io {
            path: display_path.clone(),
            source,
        })?;
        if line.trim().is_empty() || line.trim_start().starts_with('#') {
            continue;
        }
        let Some((raw_username, secret)) = line.split_once(':') else {
            return Err(invalid_line(
                &display_path,
                line_number,
                "expected user:password or user:hash",
            ));
        };
        let username = raw_username.trim();
        if username.is_empty() {
            return Err(invalid_line(
                &display_path,
                line_number,
                "username is empty",
            ));
        }
        let authentication = if valid_ntlm_hash(secret) {
            Authentication::NtlmHash {
                username: username.to_owned(),
                hash: secret.to_owned(),
            }
        } else {
            Authentication::Password {
                username: username.to_owned(),
                password: secret.to_owned(),
            }
        };
        credentials.push(Credential {
            authentication,
            domain: None,
            local_auth: false,
            kerberos: false,
            kdc_host: None,
        });
    }
    if credentials.is_empty() {
        return Err(CredentialError::EmptyFile(display_path));
    }
    Ok(credentials)
}

fn validated_username(username: &str) -> Result<String, CredentialError> {
    let username = username.trim();
    if username.is_empty() {
        Err(CredentialError::MissingSecret)
    } else {
        Ok(username.to_owned())
    }
}

fn invalid_line(path: &str, line: usize, reason: &str) -> CredentialError {
    CredentialError::InvalidLine {
        path: path.to_owned(),
        line,
        reason: reason.to_owned(),
    }
}

fn valid_ntlm_hash(value: &str) -> bool {
    fn hex_32(value: &str) -> bool {
        value.len() == 32 && value.chars().all(|character| character.is_ascii_hexdigit())
    }
    if hex_32(value) {
        return true;
    }
    let Some((lm, nt)) = value.split_once(':') else {
        return false;
    };
    hex_32(lm) && hex_32(nt)
}

fn valid_aes_key(value: &str) -> bool {
    matches!(value.len(), 32 | 64) && value.chars().all(|character| character.is_ascii_hexdigit())
}
