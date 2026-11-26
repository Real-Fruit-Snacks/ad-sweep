# Maelstrom replacement audit

## Scope and evidence

This audit covers the local `Real-Fruit-Snacks/Maelstrom` `main` branch and its CLI, target/credential parsing, validation, orchestration, NetExec execution, reporting, and operator-facing output. Maelstrom was not modified.

Evidence is classified as:

- **Runtime confirmed:** reproduced offline with mocks or a bounded local probe.
- **Source confirmed:** control/data flow is visible in source, but no live target was used.
- **Needs lab verification:** depends on NetExec or directory behavior that cannot be established safely on this host.

Baseline results:

- `259` tests collected: `258` passed and `1` failed on Windows.
- The failure is `test_check_file_permissions_secure`: Windows reports mode `0o666` after `chmod(0600)`, causing a false loose-permissions warning.
- Measured branch coverage: `16%` total. `cli/main.py` is `2%`, `core/parallel.py` `4%`, and `reporting/copy_paste.py` `3%`.
- Ruff reported `250` findings, predominantly modernization and maintainability findings; this is not a count of distinct bugs.
- README still claims `249` tests. Release `v1.0.0` has no assets. The Pages API returned 404 and the local page retains template placeholders and non-RFS artwork.
- NetExec installation from source reached wheel building but failed because `netifaces` requires Microsoft C++ build tools. Live NetExec-version and protocol compatibility are therefore verification gaps, not silently assumed behavior.

## Critical and high-priority defects

| ID | Finding | Evidence | Required replacement behavior |
|---|---|---|---|
| H01 | Multi-target success path can deadlock. `main.py` holds `_print_lock` and calls `output_direct()`, which reacquires the same non-reentrant lock. | Runtime confirmed with a mocked successful target. | One output owner; workers return target-local results and never share a print lock. |
| H02 | Debug output discloses passwords, NT hashes, AES keys, and PFX passwords. `_sanitize_cmd_args()` is not called by `debug_nxc()` and its sensitive-flag set omits AES. | Runtime confirmed. | Redact every secret at one command-rendering boundary; never print raw commands by default. |
| H03 | Proxy mode still permits direct host/service prescan sockets and system DNS resolution. | Source confirmed in `core/runner.py`; no live proxy claim is made. | No direct discovery path in proxy mode. Explicitly reject unsupported DNS/proxy combinations until routed behavior is testable. |
| H04 | Default parallel multi-credential validation ignores stop-on-success. `--continue-on-success` only affects sequential mode, while target and credential workers can multiply attempts. | Runtime confirmed: two credentials were both attempted with `continue_on_success=False`. | Sequential attempts per target by default, stop on first success, scan-wide fail budget, and no hidden target × credential multiplication. |
| H05 | CIDR expansion constructs a complete address list before enforcing `MAX_TARGETS`; huge IPv4/IPv6 networks can exhaust memory. | Source confirmed. Deliberately not reproduced with a dangerous network size. | Calculate address counts arithmetically and reject oversize ranges before iteration/allocation. |
| H06 | Mutable credential objects and global JSON state leak across targets. | Runtime confirmed for admin-state mutation and second-target identity in the first target's snapshot. | Immutable scan configuration and owned per-target state/reports. |
| H07 | Prescan-disabled multi-target JSON output references uninitialized `live_targets` and crashes. | Runtime confirmed `UnboundLocalError`. | Every branch initializes the same explicit execution plan; test output-format × prescan combinations. |
| H08 | Failed single-target execution can return success at process level because `main()` falls through. | Runtime confirmed. | Aggregate target/module outcomes into deterministic exit `0` or runtime failure `1`; Clap/usage errors exit `2`. |
| H09 | Cancellation waits for queued executor work and does not terminate active NetExec children. | Source confirmed; subprocess-tree behavior needs cross-platform lab verification. | Cooperative cancellation before queued work plus tracked child termination and bounded waits. |
| H10 | An induced AS-REP hash-file read error leaves sensitive temporary material on disk. | Runtime confirmed. | RAII cleanup for every success/error/cancel path, restrictive file creation, and cleanup regression tests. |

## Functional correctness defects

| ID | Finding | Evidence | Required replacement behavior |
|---|---|---|---|
| F01 | Network options are not propagated uniformly. There are 50 direct `run_nxc()` calls across 46 enum files; only three cache methods use `run_nxc_cached()`. Share enumeration was reproduced dropping custom port, SMB timeout, DNS server, and DNS-over-TCP. | Runtime confirmed for shares; source confirmed for the broader pattern. | One command builder applies protocol, port, DNS, verbosity, and timeout policy to every module. |
| F02 | `--no-smb` skips reachability validation but anonymous SMB probes still run. Credential validation also remains SMB-based. | Runtime confirmed for anonymous probing; source confirmed for validation. | Define explicit protocol selection. Disabling SMB must remove every SMB operation, including discovery and validation. |
| F03 | Argparse stores `args.aesKey`, while auth metadata reads `args.aes_key`. AES-only runs are reported as unauthenticated and recommendations omit AES. | Runtime confirmed for both metadata functions. | Normalize to one internal field; retain `--aes-key` and `--aesKey` aliases and test every generated command family. |
| F04 | Hostnames containing digit-hyphen text, such as `dc01-prod`, are treated as malformed ranges. Short ranges do not validate base octets; `999.999.999.1-3` is accepted. | Runtime confirmed. | Parse ranges only from valid IP-shaped input; preserve ordinary hyphenated hostnames and validate every address. |
| F05 | Credential and password files call `.strip()` on secrets, removing meaningful leading/trailing whitespace. | Runtime confirmed. | Remove only line terminators from secrets; trim usernames and identify comments separately. |
| F06 | `--spider` has no orchestration call to `enum_spider()`. Authenticated `--kerberoast` is not connected to ticket-request execution; only the no-preauth path is wired. | Source confirmed by call-site inspection. | Generate the execution plan from the same module registry used by help and dispatch; test that every exposed module has a handler. |
| F07 | Copy-paste UNC output contains four leading backslashes and two between host/share. | Runtime confirmed: `\\\\dc01\\SYSVOL` in literal output rather than `\\dc01\SYSVOL`. | Central UNC formatter with an exact string fixture. |
| F08 | Parallel copy-paste exports use identical filenames in one directory, causing overwrites/collisions. Files are created with ordinary permissions and can include `valid_credentials`. | Source confirmed. | Per-target namespaces, no default secret export, restrictive permissions where supported, and no silent overwrites. |
| F09 | Per-target text output requires truthy JSON data and reads a shared output buffer instead of the returned target-local buffer. | Source confirmed. | Format-independent target reports with owned textual/module output. |
| F10 | Share parsing searches for literal port `445`, so custom SMB ports are not parsed correctly. | Source confirmed. | Parse structured columns/known configured port rather than a fixed port literal; add versioned NetExec fixtures. |
| F11 | `--smb-timeout` is used as the universal subprocess timeout, including non-SMB commands. | Source confirmed. | Separate protocol-native options from process deadlines and name them accordingly. |
| F12 | Hostname resolution compares a resolved IP with the original target string and uses IPv4-only `gethostbyname`, producing unreliable hostname and IPv6 results. | Source confirmed. | Compare parsed addresses, support `getaddrinfo`-equivalent behavior, and distinguish unresolved names from mismatches. |
| F13 | Conflicting authentication modes are validated late or incompletely; empty `-p ''` with `-H` can select the empty password without the usual warning. | Source confirmed. | Clap conflicts plus semantic validation before any process starts. Empty passwords remain intentional and representable. |
| F14 | Recommended external commands have inconsistent shell quoting, always prefix `:` to Impacket hashes even for LM:NT input, omit complete PEM key handling, and print a `$` prompt in copy-oriented output. | Source confirmed; exact third-party CLI compatibility needs fixture verification. | Argument-vector-first command generation, per-tool rendering fixtures, complete cert handling, and prompt-free copy lines. |
| F15 | `-A` with a user list and no password implicitly enables AS-REP roasting, an active operation that operators may not expect from “all.” | Source confirmed. | Separate passive enumeration from explicit active modules; never activate roasting through a catch-all default. |

## Accuracy and verification gaps

- **LAPS:** readability is inferred from expiration metadata in one path, while the batch path always marks it unreadable. Treat current output as an accuracy risk; verify against a lab with known ACLs rather than asserting password readability from metadata.
- **NetExec output parsing:** no runnable NetExec installation was available for CLI or live-domain compatibility testing. The isolated Kali WSL source-install attempt resolved NetExec `1.5.1+1294.3999b0ab`, but could not build `netifaces 0.11.0` or `arc4 0.5.0` because the Python 3.14 development header `Python.h` was missing. Record tested NetExec versions and capture sanitized fixtures before claiming compatibility. Do not treat process exit `0` alone as proof of valid credentials or complete enumeration.
- **Cancellation/process trees:** the scaffold tests direct child cancellation and timeout. NetExec child-tree behavior and SSH/proxy wrappers still need Windows and Linux integration tests.
- **Windows ACLs:** POSIX mode checks are not a valid proxy for Windows file security. Use ACL-aware checks or suppress the misleading chmod recommendation on Windows.

## QOL and documentation requirements

1. A module registry must drive `--help`, `--list-modules`, validation, and dispatch so flags cannot become orphaned.
2. Preserve target input order in reports even when execution is parallel. Never interleave target output.
3. Default to no secret-bearing export. Reports must distinguish completed, failed, timed out, cancelled, and skipped operations.
4. Provide `--version`, `--json`, `--no-color`, non-empty `NO_COLOR`, `TERM=dumb`, and non-TTY handling with RFS `[i]`, `[ok]`, `[x]`, and `[!]` prefixes.
5. Print truthful progress and a final aggregate status. A partial scan is not exit `0`.
6. Keep active operations opt-in and make lockout-sensitive behavior visible before authentication begins.
7. Update README, Pages, release assets, test counts, support matrix, and known limitations together. No placeholder artwork or inherited non-RFS theme.

## Initial replacement acceptance boundary

The first `ad-sweep` slice is deliberately not feature-complete. It establishes the safe execution kernel with bounded target expansion, a normalized credential model, centralized SMB command construction, per-target reports, ordered parallel target execution, direct-child timeout/cancellation, JSON export, RFS terminal output, and explicit aggregate statuses. Only `target-info`, `shares`, `users`, and `groups` are exposed initially. Additional modules require fixtures, dispatch tests, and documented NetExec compatibility before exposure.

## Current implementation pass

- `--fail-limit COUNT` now applies a scan-wide authentication failure budget. The implementation reserves capacity before each NetExec launch and counts recorded failures plus in-flight attempts against the limit. `--fail-limit 1` therefore serializes attempts across target workers instead of allowing parallel overshoot.
- Only recognized NetExec authentication error strings consume the budget. Network errors and other non-authentication failures release their reservations. This classification is not a lockout-prevention guarantee and still requires live-lab validation.
- New JSON reports use owner-only `0600` permissions on Unix while retaining create-new/no-overwrite behavior. Windows reports continue to inherit the destination ACL.
- Regression coverage now includes parallel failure-budget enforcement, non-overlap with a limit of one, non-authentication failure handling, invalid limit values, and Unix report permissions. Windows passes 39 active tests; Kali WSL passes 40, with one intentionally ignored subprocess helper on both platforms.

Remaining implementation order:

1. Capture sanitized, versioned NetExec CLI fixtures and test complete process-tree cancellation on Windows and Linux.
2. Add secret-free copy-paste exports with exact UNC and argument-vector rendering fixtures.
3. Add proxy and certificate options only when routed behavior and secret handling can be tested end to end.
4. Expose additional enumeration modules one at a time with output fixtures, dispatch tests, and explicit active-operation controls.
