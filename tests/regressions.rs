use std::path::PathBuf;

use ad_sweep::cli::{Cli, Module};
use ad_sweep::credential::{load_credentials, parse_credential_file};
use ad_sweep::netexec::{build_nxc_command, redact_args, NetworkOptions};
use ad_sweep::report::unc_path;
use ad_sweep::target::{expand_targets, DEFAULT_MAX_TARGETS};
use clap::error::ErrorKind;
use clap::Parser;

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

#[test]
fn target_fixture_preserves_order_and_deduplicates() {
    let targets = expand_targets(
        fixture("targets.txt").to_str().unwrap(),
        DEFAULT_MAX_TARGETS,
    )
    .expect("fixture expands");
    assert_eq!(
        targets,
        [
            "10.0.0.1",
            "dc01-prod.corp.local",
            "10.0.0.5",
            "10.0.0.6",
            "10.0.0.7",
            "2001:db8::",
            "2001:db8::1",
            "2001:db8::2",
            "2001:db8::3",
        ]
    );
}

#[test]
fn ordinary_hyphenated_hostname_is_not_a_range() {
    assert_eq!(expand_targets("dc01-prod", 10).unwrap(), ["dc01-prod"]);
}

#[test]
fn invalid_short_range_octets_are_rejected() {
    assert!(expand_targets("999.999.999.1-3", 10).is_err());
    assert!(expand_targets("10.0.0.250-999", 10).is_err());
    assert!(expand_targets("10.0.0.9-2", 10).is_err());
}

#[test]
fn cidr_edges_are_bounded_and_correct() {
    assert_eq!(expand_targets("10.0.0.0/30", 10).unwrap().len(), 2);
    assert_eq!(expand_targets("10.0.0.0/31", 10).unwrap().len(), 2);
    assert_eq!(expand_targets("10.0.0.1/32", 10).unwrap(), ["10.0.0.1"]);
    assert_eq!(expand_targets("2001:db8::/126", 10).unwrap().len(), 4);
}

#[test]
fn huge_cidrs_fail_before_address_iteration() {
    for input in ["10.0.0.0/0", "0.0.0.0/0", "::/0", "2001:db8::/32"] {
        let error = expand_targets(input, DEFAULT_MAX_TARGETS).unwrap_err();
        assert!(error.to_string().contains("exceed"), "{input}: {error}");
    }
}

#[test]
fn credential_fixture_preserves_password_whitespace_and_hashes() {
    let credentials = parse_credential_file(&fixture("credentials.txt")).unwrap();
    assert_eq!(credentials.len(), 3);
    let alice = credentials[0].auth_args();
    let password_index = alice.iter().position(|argument| argument == "-p").unwrap();
    assert_eq!(
        alice[password_index + 1],
        "  correct horse battery staple  "
    );
    assert_eq!(credentials[1].kind(), "ntlm-hash");
    assert_eq!(credentials[2].kind(), "ntlm-hash");
    assert!(!format!("{:?}", credentials[0]).contains("correct horse"));
    assert!(!format!("{:?}", credentials[1]).contains("aad3b435"));
}

#[test]
fn aes_alias_has_one_normalized_internal_representation() {
    let key = "A".repeat(64);
    let cli = Cli::try_parse_from(["ad-sweep", "dc01", "-u", "alice", "--aesKey", &key]).unwrap();
    let credentials = load_credentials(&cli.auth).unwrap();
    assert_eq!(credentials[0].kind(), "aes-key");
    assert!(credentials[0]
        .auth_args()
        .windows(2)
        .any(|pair| pair == ["--aesKey", key.as_str()]));
}

#[test]
fn empty_password_is_intentional_but_conflicting_secrets_are_usage_errors() {
    let cli = Cli::try_parse_from(["ad-sweep", "dc01", "-u", "alice", "-p", ""]).unwrap();
    let credentials = load_credentials(&cli.auth).unwrap();
    assert!(credentials[0]
        .auth_args()
        .windows(2)
        .any(|pair| pair == ["-p", ""]));

    let error = Cli::try_parse_from([
        "ad-sweep",
        "dc01",
        "-u",
        "alice",
        "-p",
        "not-for-logs",
        "-H",
        &"A".repeat(32),
    ])
    .err()
    .expect("conflicting secrets must be rejected");
    assert_eq!(error.kind(), ErrorKind::ArgumentConflict);
    assert!(!error.to_string().contains("not-for-logs"));
}

#[test]
fn every_module_command_gets_network_options_and_redacted_diagnostics() {
    let cli = Cli::try_parse_from([
        "ad-sweep",
        "dc01",
        "-u",
        "alice",
        "-p",
        "secret",
        "--port",
        "1445",
        "--dns-server",
        "10.0.0.53",
        "--dns-tcp",
    ])
    .unwrap();
    let credential = load_credentials(&cli.auth).unwrap().remove(0);
    for module in Module::ALL {
        let command = build_nxc_command(
            &cli.nxc,
            "dc01",
            &credential,
            module,
            NetworkOptions {
                port: cli.port,
                dns_server: cli.dns_server,
                dns_tcp: cli.dns_tcp,
            },
        );
        let diagnostic = format!("{command:?}");
        assert!(!diagnostic.contains("secret"));
        for expected in [
            "--port",
            "1445",
            "--dns-server",
            "10.0.0.53",
            "--dns-tcp",
            "--verbose",
        ] {
            assert!(command.args.iter().any(|argument| argument == expected));
        }
    }
}

#[test]
fn all_secret_flag_forms_are_redacted() {
    let args = vec![
        "--aesKey=abc123".to_owned(),
        "-p".to_owned(),
        "plain-secret".to_owned(),
        "--pfx-pass".to_owned(),
        "certificate-secret".to_owned(),
    ];
    let redacted = redact_args(&args).join(" ");
    assert_eq!(
        redacted,
        "--aesKey=[REDACTED] -p [REDACTED] --pfx-pass [REDACTED]"
    );
}

#[test]
fn unc_paths_have_exact_windows_escaping() {
    assert_eq!(unc_path("dc01", "SYSVOL"), r"\\dc01\SYSVOL");
}

#[test]
fn invalid_worker_and_limit_values_are_rejected() {
    for args in [
        vec!["ad-sweep", "dc01", "--workers", "0"],
        vec!["ad-sweep", "dc01", "--workers", "65"],
        vec!["ad-sweep", "dc01", "--max-targets", "0"],
        vec!["ad-sweep", "dc01", "--max-targets", "65537"],
        vec!["ad-sweep", "dc01", "--fail-limit", "0"],
        vec!["ad-sweep", "dc01", "--fail-limit", "1000001"],
    ] {
        assert!(Cli::try_parse_from(args).is_err());
    }
}
