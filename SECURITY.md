# Security policy

## Authorized use

`ad-sweep` initiates Active Directory enumeration through NetExec. Use it only in a lab or against systems where you have explicit written permission. Credential attempts can trigger lockouts, logs, alerts, and administrative controls.

## Reporting a vulnerability

Report vulnerabilities through GitHub Security Advisories for `Real-Fruit-Snacks/ad-sweep`. Do not include credentials, hashes, tickets, target data, or identifying customer information in an issue or advisory.

## Data handling

The application runs locally, has no telemetry, and does not require an account. NetExec receives the supplied targets and credentials. Command-line secrets may be visible to the operating system process inspector; this is a limitation of the NetExec CLI interface.

`ad-sweep` redacts supplied password, hash, and AES-key values from its diagnostics and captured output. Reports can still contain sensitive usernames, hostnames, directory data, and NetExec findings. Protect and delete reports according to the engagement's handling rules.

Existing output files are not overwritten. Cancellation and error paths should be tested before relying on the tool in a sensitive engagement.
