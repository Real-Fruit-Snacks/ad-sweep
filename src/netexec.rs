use std::fmt;
use std::net::IpAddr;
use std::path::{Path, PathBuf};

use crate::cli::Module;
use crate::credential::Credential;

const SECRET_FLAGS: &[&str] = &[
    "-p",
    "--password",
    "-H",
    "--hash",
    "--aesKey",
    "--aes-key",
    "--pfx-pass",
];

#[derive(Clone, Copy, Default)]
pub struct NetworkOptions {
    pub port: Option<u16>,
    pub dns_server: Option<IpAddr>,
    pub dns_tcp: bool,
}

#[derive(Clone)]
pub struct CommandSpec {
    pub program: PathBuf,
    pub args: Vec<String>,
}

impl CommandSpec {
    pub fn redacted_args(&self) -> Vec<String> {
        redact_args(&self.args)
    }
}

impl fmt::Debug for CommandSpec {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("CommandSpec")
            .field("program", &self.program)
            .field("args", &self.redacted_args())
            .finish()
    }
}

pub fn build_nxc_command(
    program: &Path,
    target: &str,
    credential: &Credential,
    module: Module,
    network: NetworkOptions,
) -> CommandSpec {
    let mut args = vec!["smb".to_owned(), target.to_owned()];
    args.extend(credential.auth_args());
    if let Some(flag) = module.nxc_flag() {
        args.push(flag.to_owned());
    }
    if let Some(port) = network.port {
        args.extend(["--port".to_owned(), port.to_string()]);
    }
    if let Some(server) = network.dns_server {
        args.extend(["--dns-server".to_owned(), server.to_string()]);
    }
    if network.dns_tcp {
        args.push("--dns-tcp".to_owned());
    }
    args.push("--verbose".to_owned());
    CommandSpec {
        program: program.to_path_buf(),
        args,
    }
}

pub fn redact_args(args: &[String]) -> Vec<String> {
    let mut redacted = Vec::with_capacity(args.len());
    let mut hide_next = false;
    for argument in args {
        if hide_next {
            redacted.push("[REDACTED]".to_owned());
            hide_next = false;
            continue;
        }
        if SECRET_FLAGS.contains(&argument.as_str()) {
            redacted.push(argument.clone());
            hide_next = true;
            continue;
        }
        if let Some((flag, _)) = argument.split_once('=') {
            if SECRET_FLAGS.contains(&flag) {
                redacted.push(format!("{flag}=[REDACTED]"));
                continue;
            }
        }
        redacted.push(argument.clone());
    }
    redacted
}

pub fn has_authentication_failure(stdout: &str, stderr: &str) -> bool {
    const AUTH_ERRORS: &[&str] = &[
        "STATUS_LOGON_FAILURE",
        "STATUS_ACCOUNT_LOCKED_OUT",
        "STATUS_ACCOUNT_DISABLED",
        "STATUS_PASSWORD_EXPIRED",
        "STATUS_PASSWORD_MUST_CHANGE",
        "STATUS_ACCOUNT_RESTRICTION",
    ];
    let output = format!("{stdout}\n{stderr}").to_uppercase();
    AUTH_ERRORS.iter().any(|error| output.contains(error))
}
