# AGENTS.md — Repository Guardrails (Real-Fruit-Snacks)

This repository is part of **Real-Fruit-Snacks** (**RFS**) and follows the **Cyclorama Dawn — Steel & Beacon Orange** brand system (`Real-Fruit-Snacks/rfs-brand`).

## Core Commitments
1. **Local-first by default:** Operate directly on the user's machine with zero accounts, zero telemetry, and zero third-party CDN calls.
2. **Plain, specific, honest voice:** No emoji, no hype copy, no exclamation marks in headings or descriptions.
3. **Verifiable outputs:** Every command and UI state displays plain inputs, outputs, and explicit status words (`[ok]`, `[!]`, `[x]`, `[i]`).

## Brand & UI Rules
- Dark mode `#050507` is the explicit web default; light mode `#F5F7F9` is opt-in.
- Palette: Glacial Steel `#1F547A` and Maritime Beacon Orange `#F06E2B`. Gradients interpolate in Cartesian `in oklab`.
- Self-host Big Shoulders Stencil, Albert Sans, and Azeret Mono. Load `rfs.css` followed by `rfs-components.css`.
- CLIs respect non-empty `NO_COLOR`, `TERM=dumb`, and non-TTY stdout. Keep `[i]`, `[ok]`, `[x]`, and `[!]` meaningful without color. Exit `0` on success, `1` on runtime failure, and `2` on invalid usage.
- Never print credentials, hashes, AES keys, certificate passwords, or unredacted command lines in diagnostics.
- Run `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, and `cargo test` before publishing changes.
