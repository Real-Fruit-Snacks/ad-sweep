# ad-sweep

Runs isolated Active Directory enumeration with NetExec

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/assets/cover-dark.svg">
  <img src="docs/assets/cover-light.svg" alt="Ad Sweep. Golden light reaches a snowy lookout and the tall firs on either side of its winding trail." width="100%">
</picture>

```sh
git clone https://github.com/Real-Fruit-Snacks/ad-sweep.git
cd ad-sweep
cargo install --path .

# Run an anonymous SMB target-info sweep
ad-sweep 10.0.0.1-2 --module target-info
```

- **Bounded target expansion:** Accepts IPv4/IPv6 addresses, hostnames, CIDRs, IPv4 ranges, or UTF-8 target files; calculates network size before iteration and enforces a 65,536-target cap (`--max-targets` to lower).
- **Sequential credentials & redaction:** Tries credential files one at a time per target, enforces an optional scan-wide `--fail-limit` across workers, stops after the first complete credential unless `--continue-on-success` is set, and redacts passwords, NT hashes, and AES keys from diagnostics and captured output.
- **Four SMB modules -> ordered reports:** Runs `target-info`, `shares`, `users`, and `groups` with centralized SMB/DNS options, cancellable direct children, and target-local stdout or non-overwriting JSON reports (`--json`, `--output`).
- **Local prerequisites:** Requires Rust `1.85+` to build from source and a local NetExec installation (`nxc` in `PATH` or `--nxc PATH`); zero accounts or telemetry.

## Documentation

- [Project Page](https://real-fruit-snacks.github.io/ad-sweep/)
- [Usage, CLI Reference & Known Issues](docs/USAGE.md)
- [Replacement Audit](docs/MAELSTROM-AUDIT.md)
- [Changelog](CHANGELOG.md) · [Security](SECURITY.md)
- [Issues](https://github.com/Real-Fruit-Snacks/ad-sweep/issues): questions and bug reports

## Reporting an issue

Keep personal details and private system names out of public reports.
Check screenshots for account details before sharing them.
Use the [security policy](SECURITY.md) for sensitive reports.

## License

[MIT](LICENSE). For authorized security testing with explicit written permission only.
