# Instructions for coding agents

Relay is a personal distributed computer environment: your devices
discover one another, share what they are allowed to share and work
together, while each keeps its own operating system
([README](README.md), [architecture](docs/architecture/overview.md),
[roadmap](docs/roadmap.md)). It is built on the ixOS framework
([GeneralKnowledge/ixOS](https://github.com/GeneralKnowledge/ixOS)) and
came from ixOS's `examples/relay` with its history.

## Layout

| Path | What |
|---|---|
| `crates/core` | The `relay-core` crate: everything in Rust today (identity, trust, connections, outbox, `relay.db`, messaging, Workshop), the UniFFI API, and the `relay` command (`--features cli`; `relay listen` is the daemon) and `relay-mailbox` (`--features server`) |
| `crates/messaging` | chat-core, chat-server, chat-cli: their own Cargo workspace |
| `apps/relay-iphone` | The SwiftUI app, built with ixOS's `forge` and xtool |
| `apps/relay-android` | The Android app (Compose), linking `crates/core` |
| `docs/` | Architecture, security, roadmap, and each part's design history |
| `verification/` | Lean models |
| `research/` | Spikes |

## Rules

1. **Scope.** Work towards the current milestone in [the roadmap](docs/roadmap.md).
   Its "Not in M0 to M5" list is out of scope unless Reuben asks.
2. **Don't create structure ahead of need.** Subsystems are modules of
   `crates/core` until a reason in [the overview](docs/architecture/overview.md#the-code)
   applies; no empty crates or apps.
3. **Rust owns state and rules; Swift and Kotlin present them.** View
   models import Foundation and Observation (and the bindings) only, so
   they test on Linux. ixOS's [ffi-policy.md](https://github.com/GeneralKnowledge/ixOS/blob/main/docs/ffi-policy.md)
   and [ios-ui.md](https://github.com/GeneralKnowledge/ixOS/blob/main/docs/ios-ui.md) apply.
4. **Accessibility identifiers on every interactive control**, named
   `screen.element`, with labels a VoiceOver user understands.
5. **Log through `forge_runtime::logging`. Never log user content**
   (counts and states only).
6. **Security rules** ([threat model](docs/security/threat-model.md)): a
   new capability is off by default, granted per device, revocable, and
   refused for revoked devices at once; origin is the authenticated
   connection, never a message field; a limit the OS can't enforce isn't
   offered; every boundary claimed has a test that tries to cross it.
7. **Never edit `Generated/` by hand.** With an ixOS checkout at the pinned
   rev: `FORGE_WORKSPACE=<ixOS> forge bindings generate --project apps/relay-iphone`
   (and `apps/relay-android`), and commit the result.
8. **The framework lives in ixOS.** A change Relay needs in forge-app,
   forge-runtime, forge-storage, forge-net, forge-services or ForgeKit is
   an ixOS PR first. Then bump the pin here in one PR: the `rev` in every
   `Cargo.toml` (they must match), `IXOS_REV` in `.github/workflows/`,
   and the ForgeKit version in `apps/relay-iphone/Package.swift`.
9. **Physical device steps:** say which step needs the iPhone and what it
   proves. "Passed on iPhone" needs a run reported by a person; never
   record a skipped run as passing.

## Checking your work

```bash
cargo fmt --manifest-path crates/core/Cargo.toml --all -- --check
cargo clippy --manifest-path crates/core/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path crates/core/Cargo.toml
cargo fmt --manifest-path crates/messaging/Cargo.toml --all -- --check
cargo clippy --manifest-path crates/messaging/Cargo.toml --workspace --all-targets -- -D warnings
cargo test --manifest-path crates/messaging/Cargo.toml --workspace
```

Swift compiles only with the Darwin SDK. The iPhone app is built on the
maintainer's Linux laptop with xtool, inside ixOS's Device Lab (ixOS has
this repository as a submodule at `examples/relay`), through ixOS's build
queue (`scripts/check-ios-xtool.sh`, `forge run ios --project
examples/device-lab`). Never start a heavy build on the laptop outside
`forge queue run`. In a session that didn't compile the Swift, say so.

## The phone

Relay is tested inside ixOS's Device Lab, the one app on the phone that
hosts every app: bump the submodule in ixOS, then the combined Device Lab
build installs it by cable, with Reuben's go. Relay doesn't get its own
phone slot unless he asks.
