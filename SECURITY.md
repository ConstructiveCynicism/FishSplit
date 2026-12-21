# Security Policy

## Supported Versions

Only the latest [release](https://github.com/ConstructiveCynicism/FishSplit/releases) and any commits afterwards are considered "supported" in terms of security.

## Reporting a Vulnerability

Private message ConstructiveCynicism at any point of contact:
- [Private vulnerability reporting](https://github.com/ConstructiveCynicism/FishSplit/security/advisories/new) on GitHub
- @constructivecynicism on Discord

## What the tool touches

It reads the memory of the running Silksong process and nothing else: it never writes to the game, and the reading code runs inside LiveSplit's WebAssembly sandbox, which can only read process memory and report strings back. It makes no network connections. It writes two files, its own `config.toml` and a log beside it.

## Verifying a Download

Every release is built and attested by this repository's GitHub Actions workflow. To check that the file you have is the one it built:

```
gh attestation verify FishSplit-windows-x64.exe --repo ConstructiveCynicism/FishSplit
```

The builds are not code-signed, so Windows SmartScreen and macOS Gatekeeper will warn on the first run of a new release.
