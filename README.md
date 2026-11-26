# ad-sweep

Runs isolated Active Directory enumeration with NetExec

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/assets/cover-dark.svg">
  <img alt="ad-sweep: bounded targets flow through isolated NetExec execution into ordered JSON reports" src="docs/assets/cover-light.svg" width="100%">
</picture>

```powershell
git clone https://github.com/Real-Fruit-Snacks/ad-sweep.git
cd ad-sweep
cargo install --path .
```

`ad-sweep` is a ground-up Rust replacement for Maelstrom. It wraps a local NetExec installation with bounded target expansion, sequential credential attempts, isolated per-target state, cancellable processes, and ordered reports. It is an early vertical slice, not yet a feature-complete Maelstrom replacement.

For authorized security testing with explicit written permission only.

## What's in it

| Command / File | Does |
|---|---|
| `ad-sweep TARGET` | Run SMB target-info with an anonymous session |
| `ad-sweep TARGET -u USER -p PASS --module shares,users` | Enumerate shares and users with one credential |
| `ad-sweep TARGET -C credentials.txt` | Try credentials sequentially and stop after the first completed attempt |
| `ad-sweep TARGET -C credentials.txt --fail-limit 1` | Stop new authentication attempts after one recognized authentication failure |
| `ad-sweep --list-modules` | List implemented modules without running NetExec |
| `ad-sweep TARGET --json` | Emit a structured per-target report to stdout |
| `ad-sweep TARGET --output results.json` | Create a new JSON report without overwriting an existing file |
| `docs/MAELSTROM-AUDIT.md` | Document legacy defects, evidence, and replacement requirements |

Implemented modules: `target-info`, `shares`, `users`, and `groups`.

Targets can be IPv4/IPv6 addresses, hostnames, CIDR networks, IPv4 ranges, or an existing UTF-8 target file. Expansion is capped at 65,536 targets and oversize networks are rejected before iteration. Use `--max-targets` to set a lower cap.

## Requirements

- Rust `1.85` or newer to build from source
- NetExec available at `nxc` in `PATH`, or pass `--nxc PATH`
- A lab or other environment where you have explicit authorization to enumerate

NetExec `1.5.x` is the initial compatibility target, not a verified compatibility claim. The isolated Kali source-install attempt could not build `netifaces` and `arc4` because Python development headers were missing. Mocked tests do not establish NetExec CLI, live directory, or version-wide protocol behavior.

## Operator behavior

- Targets may run in parallel; credentials always remain sequential per target.
- `--continue-on-success` explicitly tests later credentials. Without it, the first credential completing all selected modules ends that target's attempts.
- `--fail-limit N` applies a scan-wide authentication failure budget. Recorded failures plus in-flight attempts never exceed `N`, so `--fail-limit 1` serializes attempts across target workers. Only recognized NetExec authentication errors consume the budget.
- Ctrl+C cancels queued work and terminates tracked direct child processes. Process-tree behavior still requires platform integration testing.
- Existing report files are never overwritten. New reports use owner-only `0600` permissions on Unix; Windows files inherit the destination ACL.
- Passwords, hashes, and AES keys are redacted from diagnostics and captured NetExec output.
- `NO_COLOR`, `TERM=dumb`, non-TTY stdout, and `--no-color` disable ANSI color. Status remains visible through `[i]`, `[ok]`, `[x]`, and `[!]`.
- Exit codes: `0` complete success, `1` runtime/partial/cancelled scan, `2` invalid usage.

## Tested on

- Windows · Rust `1.100.0` · 39 active tests passed with a mocked NetExec runner
- Kali Linux WSL · Rust `1.100.0` · 40 active tests passed, including owner-only report permissions
- Documentation · 375, 768, 1024, and 1440 pixel viewports · no console errors or failed requests
- Not tested: macOS, live directory targets, proxied execution, or NetExec subprocess trees

## Known issues

- Only four SMB modules are implemented. The remaining Maelstrom modules require fixtures and dispatch tests before exposure.
- Proxy routing, certificates, and secret-free copy-paste exports are not implemented in this slice.
- The failure budget recognizes specific NetExec authentication error strings and is not an account-lockout prevention guarantee. Validate classification and domain policy behavior in a dedicated lab.
- No direct-socket prescan or implicit roasting is performed.
- See `docs/MAELSTROM-AUDIT.md` for verification gaps and the replacement acceptance boundary.

## Development

```powershell
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test --all-targets
```

## License

MIT
