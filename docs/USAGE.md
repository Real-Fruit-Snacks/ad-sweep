# ad-sweep Usage, CLI Reference & Known Issues

`ad-sweep` wraps a local NetExec installation with bounded target expansion, sequential credential attempts, isolated per-target state, cancellable direct child processes, and ordered reports.

For authorized security testing with explicit written permission only.

## What's in it

| Command | Does |
|---|---|
| `ad-sweep TARGET` | Run SMB `target-info` with an anonymous session |
| `ad-sweep TARGET -u USER -p PASS --module shares,users` | Enumerate shares and users with one credential |
| `ad-sweep TARGET -C credentials.txt` | Try credentials sequentially and stop after the first completed attempt |
| `ad-sweep TARGET -C credentials.txt --fail-limit 1` | Stop new authentication attempts after one recognized authentication failure |
| `ad-sweep --list-modules` | List implemented modules without running NetExec |
| `ad-sweep TARGET --json` | Emit a structured per-target report to stdout |
| `ad-sweep TARGET --output results.json` | Create a new JSON report without overwriting an existing file |
| `ad-sweep --version` | Print version in RFS format (`ad-sweep v0.1.0`) |

### Implemented SMB modules

| Module | NetExec flag | Description |
|---|---|---|
| `target-info` | *(default)* | SMB identity and signing information |
| `shares` | `--shares` | SMB share names and permissions |
| `users` | `--users` | SMB user enumeration |
| `groups` | `--groups` | SMB group enumeration |

Pass `--module` (or `--modules`) repeatedly or comma-separated (for example `--module shares,users`). Defaults to `target-info`.

### Target syntax and limits

`TARGET` accepts:

- Single IPv4 or IPv6 address (for example `10.0.0.10`, `2001:db8::1`)
- Hostname, including hyphenated hostnames (for example `dc01-prod`)
- IPv4 or IPv6 CIDR network (for example `10.0.0.0/24`; IPv4 prefixes `/30` and wider exclude network and broadcast addresses)
- IPv4 short range (`10.0.0.1-20`) or full same-family IP range (`10.0.0.1-10.0.0.20`)
- Existing UTF-8 target file (one target spec per line; blank lines and `#` comments are skipped)

Targets are deduplicated while preserving input order. Expansion size is calculated arithmetically before iteration so oversize networks are rejected immediately. Expansion is capped at `65,536` targets by default; pass `--max-targets N` (`1..=65536`) to set a lower cap.

### CLI options

| Flag | Default | Purpose |
|---|---|---|
| `--module`, `--modules LIST` | `target-info` | SMB enumeration modules to run (repeatable or comma-separated) |
| `--list-modules` | `false` | List implemented modules without requiring a target or NetExec |
| `-u`, `--user USER` | *(anonymous)* | Username; requires `-p`, `-H`, `--aes-key`, or `--use-kcache` |
| `-p`, `--password PASS` | *(none)* | Password; an explicitly empty password is preserved |
| `-H`, `--hash HASH` | *(none)* | NT hash (32 hex chars) or `LM:NT` hash |
| `--aes-key`, `--aesKey KEY` | *(none)* | Kerberos AES-128 (32 hex) or AES-256 (64 hex) key |
| `-C`, `--credentials PATH` | *(none)* | Existing UTF-8 credential file (`user:password` or `user:hash` per line) |
| `--use-kcache` | `false` | Use the Kerberos credential cache |
| `-d`, `--domain DOMAIN` | *(none)* | Domain name |
| `--local-auth` | `false` | Authenticate against the local SAM |
| `-k`, `--kerberos` | `false` | Use Kerberos authentication |
| `--kdc-host`, `--kdcHost HOST` | *(none)* | Key Distribution Center hostname or address (requires `-k`, `--aes-key`, or `--use-kcache`) |
| `--nxc PATH` | `nxc` | NetExec executable path or name |
| `--port PORT` | *(NetExec default)* | SMB port passed to every module (`1..=65535`) |
| `--dns-server IP` | *(none)* | DNS server passed to every NetExec invocation |
| `--dns-tcp` | `false` | Request DNS over TCP in every NetExec invocation |
| `--timeout SECONDS` | `60` | Per-process deadline in seconds (`1..=3600`) |
| `--workers COUNT` | `4` | Maximum concurrent targets (`1..=64`; credentials stay sequential) |
| `--continue-on-success` | `false` | Test later credentials after one completes all selected modules |
| `--fail-limit COUNT` | *(none)* | Stop new authentication attempts after `COUNT` recognized auth failures (`1..=1000000`) |
| `--max-targets COUNT` | `65536` | Maximum expanded targets (`1..=65536`) |
| `--json` | `false` | Emit only the structured JSON scan report to stdout |
| `--output PATH` | *(none)* | Write a new JSON report file; existing files are never overwritten |
| `--no-color` | `false` | Disable ANSI colors explicitly |

Credential files (`-C`) skip blank lines and `#` comments, trim whitespace around usernames, and preserve leading/trailing whitespace in passwords. Values matching a 32-hex NT or `LM:NT` hash are treated as NTLM hashes.

## Requirements

- Rust `1.85` or newer to build from source
- NetExec available at `nxc` in `PATH`, or pass `--nxc PATH`
- A lab or other environment where you have explicit written authorization to enumerate

NetExec `1.5.x` is the initial compatibility target, not a verified compatibility claim. The isolated Kali source-install attempt could not build `netifaces` and `arc4` because Python development headers were missing. Mocked tests do not establish NetExec CLI, live directory, or version-wide protocol behavior.

## Operator behavior

- Targets may run in parallel (up to `--workers`); credentials always remain sequential per target.
- `--continue-on-success` explicitly tests later credentials. Without it, the first credential completing all selected modules ends that target's attempts.
- `--fail-limit N` applies a scan-wide authentication failure budget. Recorded failures plus in-flight attempts never exceed `N`, so `--fail-limit 1` serializes attempts across target workers. Only recognized NetExec authentication errors (`STATUS_LOGON_FAILURE`, `STATUS_ACCOUNT_LOCKED_OUT`, `STATUS_ACCOUNT_DISABLED`, `STATUS_PASSWORD_EXPIRED`, `STATUS_PASSWORD_MUST_CHANGE`, `STATUS_ACCOUNT_RESTRICTION`) consume the budget.
- Ctrl+C cancels queued work and terminates tracked direct child processes. Process-tree behavior still requires platform integration testing.
- Existing report files are never overwritten. New reports use owner-only `0600` permissions on Unix; Windows files inherit the destination ACL.
- Passwords, hashes, and AES keys are redacted from diagnostics and captured NetExec output.
- `NO_COLOR`, `TERM=dumb`, non-TTY stdout, and `--no-color` disable ANSI color. Status remains visible through `[i]`, `[ok]`, `[x]`, and `[!]`.
- Exit codes: `0` complete success, `1` runtime, partial, cancelled, or unreadable-input failure, `2` invalid usage or arguments.

## Tested on

- Windows · Rust `1.100.0` · 39 active tests passed with a mocked NetExec runner
- Kali Linux WSL · Rust `1.100.0` · 40 active tests passed, including owner-only report permissions
- Documentation · 375, 768, 1024, and 1440 pixel viewports · no console errors or failed requests
- Not tested: macOS, live directory targets, proxied execution, or NetExec subprocess trees

## Known issues

- Only four SMB enumeration modules (`target-info`, `shares`, `users`, and `groups`) are implemented in this release. Additional enumeration modules require fixtures and dispatch tests before exposure.
- Proxy routing, certificate authentication, non-SMB protocol modules, and secret-free copy-paste exports are not implemented yet.
- The failure budget recognizes specific NetExec authentication error strings and is not an account-lockout prevention guarantee. Validate classification and domain policy behavior in a dedicated lab.
- No direct-socket prescan or implicit roasting is performed.
- Direct-child cancellation is tested; descendant processes and proxy wrappers still require Windows and Linux integration coverage.
- Reports can contain sensitive usernames, hostnames, and directory findings even though supplied password, hash, and AES-key values are redacted.
- For historical replacement context, verification gaps, and acceptance criteria, see [MAELSTROM-AUDIT.md](MAELSTROM-AUDIT.md).

## Development

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked --all-targets
```
