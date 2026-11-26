use std::net::IpAddr;
use std::path::PathBuf;

use clap::{Args, Parser, ValueEnum};
use serde::Serialize;

#[derive(Parser)]
#[command(
    name = "ad-sweep",
    version = concat!("v", env!("CARGO_PKG_VERSION")),
    about = "Runs isolated Active Directory enumeration with NetExec",
    long_about = None
)]
pub struct Cli {
    /// IP, hostname, CIDR, range, or an existing targets file
    #[arg(value_name = "TARGET", required_unless_present = "list_modules")]
    pub target: Option<String>,

    /// Enumeration modules to run (repeat or comma-separate)
    #[arg(
        long = "module",
        visible_alias = "modules",
        value_enum,
        value_delimiter = ',',
        default_value = "target-info"
    )]
    pub modules: Vec<Module>,

    /// List implemented modules without running a scan
    #[arg(long)]
    pub list_modules: bool,

    #[command(flatten)]
    pub auth: AuthArgs,

    /// NetExec executable
    #[arg(long, value_name = "PATH", default_value = "nxc")]
    pub nxc: PathBuf,

    /// SMB port passed to every module
    #[arg(long, value_parser = clap::value_parser!(u16).range(1..))]
    pub port: Option<u16>,

    /// DNS server passed to every NetExec invocation
    #[arg(long)]
    pub dns_server: Option<IpAddr>,

    /// Request DNS over TCP in every NetExec invocation
    #[arg(long)]
    pub dns_tcp: bool,

    /// Per-process deadline in seconds
    #[arg(long, default_value_t = 60, value_parser = clap::value_parser!(u64).range(1..=3600))]
    pub timeout: u64,

    /// Maximum concurrent targets (credentials stay sequential)
    #[arg(long, default_value_t = 4, value_parser = parse_workers)]
    pub workers: usize,

    /// Test later credentials after one completes all selected modules
    #[arg(long)]
    pub continue_on_success: bool,

    /// Stop new authentication attempts after this many authentication failures
    #[arg(
        long,
        value_name = "COUNT",
        value_parser = clap::value_parser!(u64).range(1..=1_000_000)
    )]
    pub fail_limit: Option<u64>,

    /// Maximum expanded targets
    #[arg(long, default_value_t = 65_536, value_parser = parse_max_targets)]
    pub max_targets: usize,

    /// Emit only the JSON scan report to stdout
    #[arg(long)]
    pub json: bool,

    /// Write a new JSON report; existing files are never overwritten
    #[arg(long, value_name = "PATH")]
    pub output: Option<PathBuf>,

    /// Disable ANSI colors explicitly
    #[arg(long)]
    pub no_color: bool,
}

fn parse_workers(value: &str) -> Result<usize, String> {
    let workers = value
        .parse::<usize>()
        .map_err(|_| "workers must be a positive integer".to_owned())?;
    if (1..=64).contains(&workers) {
        Ok(workers)
    } else {
        Err("workers must be between 1 and 64".to_owned())
    }
}

fn parse_max_targets(value: &str) -> Result<usize, String> {
    let targets = value
        .parse::<usize>()
        .map_err(|_| "max-targets must be a positive integer".to_owned())?;
    if (1..=65_536).contains(&targets) {
        Ok(targets)
    } else {
        Err("max-targets must be between 1 and 65536".to_owned())
    }
}

#[derive(Args)]
pub struct AuthArgs {
    /// Username
    #[arg(short = 'u', long)]
    pub user: Option<String>,

    /// Password; an explicitly empty password is preserved
    #[arg(
        short = 'p',
        long,
        requires = "user",
        conflicts_with_all = ["hash", "aes_key", "use_kcache", "credentials"]
    )]
    pub password: Option<String>,

    /// NT hash or LM:NT hash
    #[arg(
        short = 'H',
        long,
        requires = "user",
        conflicts_with_all = ["aes_key", "use_kcache", "credentials"]
    )]
    pub hash: Option<String>,

    /// Kerberos AES-128 or AES-256 key
    #[arg(
        long,
        visible_alias = "aesKey",
        requires = "user",
        conflicts_with_all = ["use_kcache", "credentials"]
    )]
    pub aes_key: Option<String>,

    /// Existing UTF-8 credential file (one user:secret per line)
    #[arg(short = 'C', long, conflicts_with = "user")]
    pub credentials: Option<PathBuf>,

    /// Use the Kerberos credential cache
    #[arg(long, conflicts_with = "credentials")]
    pub use_kcache: bool,

    /// Domain name
    #[arg(short = 'd', long)]
    pub domain: Option<String>,

    /// Authenticate against the local SAM
    #[arg(long, conflicts_with_all = ["kerberos", "use_kcache", "aes_key"])]
    pub local_auth: bool,

    /// Use Kerberos authentication
    #[arg(short = 'k', long)]
    pub kerberos: bool,

    /// Key Distribution Center hostname or address
    #[arg(long, visible_alias = "kdcHost")]
    pub kdc_host: Option<String>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, ValueEnum)]
#[serde(rename_all = "kebab-case")]
pub enum Module {
    TargetInfo,
    Shares,
    Users,
    Groups,
}

impl Module {
    pub const ALL: [Module; 4] = [
        Module::TargetInfo,
        Module::Shares,
        Module::Users,
        Module::Groups,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::TargetInfo => "target-info",
            Self::Shares => "shares",
            Self::Users => "users",
            Self::Groups => "groups",
        }
    }

    pub const fn description(self) -> &'static str {
        match self {
            Self::TargetInfo => "SMB identity and signing information",
            Self::Shares => "SMB share names and permissions",
            Self::Users => "SMB user enumeration",
            Self::Groups => "SMB group enumeration",
        }
    }

    pub const fn nxc_flag(self) -> Option<&'static str> {
        match self {
            Self::TargetInfo => None,
            Self::Shares => Some("--shares"),
            Self::Users => Some("--users"),
            Self::Groups => Some("--groups"),
        }
    }
}
