# Engineering audit, December 2026

An audit of the Relay code as it stands on the standalone branch (the code
moved out of ixOS, unchanged apart from the "Stand alone" commit). It
covers the Rust implementation, networking, cryptography, persistence,
tests and platform support, and checks each against the roadmap
([roadmap.md](../roadmap.md)). Each finding gives its evidence, a fix and
the milestone it blocks.

Swift was not compiled for this audit. Every Linux claim below was read
in the code or, where marked **reproduced**, run.

## Summary

| # | Finding | Severity | Blocks |
|---|---|---|---|
| 1 | The data folder and `relay.db` are readable by every local user | High | M0 |
| 2 | A damaged `relay.db` silently resets all trust and history | Medium | M4 (and M0's "durable state") |
| 3 | An item can be acknowledged and then lost on power cut | Medium | M4 |
| 4 | No test cuts a link, restarts a daemon mid-delivery or crashes the store | Medium | M1, M4 |
| 5 | Presence is inferred; neither side sees a disconnect | Medium | M1 |
| 6 | `relay listen` has no service unit and `relay status` doesn't say whether it runs | Medium | M0 |
| 7 | The CLI isn't ready for macOS, and CI never builds it there | Medium | M1 (if the second computer is the iMac), M2 |
| 8 | No owner identity: the environment key has no recovery or revocation design yet | Medium | M5 (design before M2) |
| 9 | Resource accounting and task isolation don't exist in code | Expected | M2, M3 |
| 10 | No schema backup before a migration | Low | M4 |
| 11 | Control socket is chmod'd after bind | Low | M0 |
| 12 | `device.key` permissions aren't checked on read; the rename isn't made durable | Low | M0 |
| 13 | No dependency audit in CI | Low | M0 |
| 14 | One relay and one lookup server, both the maintainer's | Low | M1 real run |
| 15 | Notes and messages aren't re-checked against revocation before saving | Low | none |

What holds up well is listed at the end.

**Fixed since (M0 batch, Reuben's go 2026-12-05):** 1 and 11 (the data
folder is made 0700 on every open, and the service unit sets
`UMask=0077`), 12 (the folder is synced after the key's rename; a key
file others can read is made 0600 again), 6 (`deploy/relay.service`;
`relay status` says whether the daemon listens), 13 (`audit.yml`; it found
`url` 2.5.8 and `curve25519-dalek` 5.0.0, both updated; dalek 4.1.3 under
spake2 stays, ignored with the reason in the workflow), and 7's hostname
(read from the kernel, with the `hostname` command on macOS).

**Fixed in the second batch:** 5 (`check_presence`: a listening daemon
asks the owner's own devices every 30 s and a disconnect shows within
60 s; a device that answers again gets what waited for it at once), 4's
networking part (`tests/networking.rs` cuts the link by closing one
device, proves both states, the bound, recovery with no re-pairing and
exactly-once delivery), 2 (daily copies in `backups/`, the last 7 kept;
a damaged database comes back from the newest healthy copy, with a notice
saying how old it is), 3 (`synchronous = FULL` on `relay.db`), and 7's CI
job (`macos` in `rust.yml`, first run at the switch to main). 10 was
wrong: forge-storage already copies the database before any migration
(`relay.v<n>.db`, by `VACUUM INTO`). Going back to a copy never undoes a revocation: every revocation (and
re-trust) is also appended, synced, to `revocations.log` before it is
committed, and a restore revokes again each device whose last entry there
is a revocation (Reuben's rollback point, 2026-12-05; pool policy needs
the same rule when the Workshop stack moves over). Still open: 4's recovery suite
(restarts at each step of a delivery), the real-network run, 7's data
folder and launchd plist, 8, 14, 15.

## 1. The data folder and `relay.db` are readable by every local user (High)

**Reproduced.** With the usual umask 022, `RELAY_DATA=$T/fr relay name`
creates `fr/` as 0755, and `relay.db` and `.forge-app.lock` as 0644. Any
other account on the machine can copy `relay.db` and read the trusted
device list, addresses, grants, message history and mailbox passes. The
threat model treats the device key (0600) as the thing to protect on a
shared or stolen machine, but the database next to it is open.

Code: `crates/core/src/bin/relay.rs` `data_dir()` and `open()` create the
folder with default permissions; forge-storage's `Database::open` creates
the file with default permissions. Received files (`codes/received`) are
in the same folder.

**Fix (in Relay, no framework change):**
- Before `RelayCore::new`, create the data folder with mode 0700
  (`DirBuilder::mode(0o700)`), and on every start `chmod 0700` an existing
  one owned by this user. With the folder closed, the files inside need no
  change; also set `umask(0o077)` at the top of `main` in the `relay`
  binary so everything it creates later (WAL files, received files,
  the socket) is private.
- A test in `tests/core.rs` that opens a fresh data folder under umask 022
  and asserts 0700 on the folder.
- On iOS and Android the app sandbox already does this.

## 2. A damaged `relay.db` silently resets all trust and history (Medium)

forge-storage opens with a `quick_check`; on damage it renames the file to
`relay.db.corrupt-<time>` and Relay starts with an empty database. The
device key survives, so the device keeps its identity, but every trusted
device, grant, pending delivery and message is gone, and the other devices
still trust it. There is no copy to restore from and nothing in `relay
status` says it happened beyond the `saved_data_set_aside` call the apps
can show.

**Fix:**
- Keep a rolling backup: after the first open of the day (and before every
  migration, see 10), copy the database with SQLite's online backup API
  (`rusqlite::backup`) to `backups/relay-<date>.db`, keeping the last 7.
- On a move-aside, open the newest backup that passes `quick_check`
  instead of starting empty, and record a "restored from <date>" event the
  CLI and apps show. Deliveries after that date are retried by the other
  side's outbox (it keeps them 30 days) and duplicates are dropped by
  received ids, so most of the gap heals by itself.
- `relay export` / `relay import` of the trust list (devices, grants,
  `mine`) as a signed file, for moving to a new disk.
- A test that corrupts the file (write garbage over page 2), reopens, and
  asserts the trust list came back from the backup.

This is the "storage: backup, migration and corruption recovery" gap from
the review, and it belongs in M4's acceptance.

## 3. An item can be acknowledged and then lost on power cut (Medium)

The order on the receiving side is correct: `device.rs` `answer()` saves
the note, message or file in one transaction and only then replies
`Done`, and the sender removes the item from its outbox when it reads
`Done`. But forge-storage opens every database with `journal_mode = WAL`
and `synchronous = NORMAL` (`forge-storage/src/database.rs:196`). In that
mode a commit survives a process crash but not a power cut: the last
transactions can be rolled back on the next boot. A power cut on the
receiver just after `Done` loses the item for good, because the sender
has already dropped it.

The sender side is safe: losing its "delivered" mark only causes a resend,
which the receiver drops by id.

**Fix:** run `PRAGMA synchronous = FULL` on `relay.db` after opening (one
line in `Store::open`, no framework change). The cost is one extra fsync
per commit, which Relay's write rate can afford. Alternatively make it a
forge-storage option, which would be an ixOS PR first (rule 8). Mailbox
servers should do the same for receipts.

## 4. No test cuts a link, restarts a daemon mid-delivery or crashes the store (Medium)

The test suites (`crates/core/tests`: ai, away, core, device_chat,
groups, introducer, mailbox, outbox, resolver, rooms, servers, sites,
store, trusted, plus property tests for parsing, trust and mailbox) cover
the protocol and the rules well. None of them:
- cuts a connection in the middle of a file and proves the transfer
  resumes or restarts and ends exactly once;
- stops and restarts a daemon with items pending, on either side;
- kills the process between "saved" and `Done` (the redelivery path);
- simulates a network change (address change, relay-only path);
- runs on macOS.

**Fix:** the two suites the roadmap already names, with these cases:
- `tests/networking.rs` (M1): two nodes in one process; drop the link
  (close the endpoint or block its socket) during a send, during a file,
  and while idle; assert both presence states change and recover, the
  outbox delivers exactly once, and nothing asks for re-pairing.
- `tests/recovery.rs` (M4): restart either core at each step of a
  delivery (before send, after save before `Done`, after `Done` before the
  sender's commit); corrupt the database (finding 2).
- For the real-world part Reuben asked for (NAT, intermittent links), a
  short scripted run on the M1 machines: same LAN, then one side behind
  a phone hotspot (different NAT, relay path), then the link pulled for
  two minutes. Recorded as a person-run result, never assumed.

## 5. Presence is inferred; neither side sees a disconnect (Medium)

`presence.rs` derives Nearby from Bonjour and Reachable from "a connection
worked in the last 5 minutes" (`REACHABLE_FOR_MS`). Nothing probes, so a
device that went away shows Reachable for up to 5 minutes, and one that
came back shows Offline until something is sent. This is the M1 "to do"
in the roadmap; it is listed here because it is what M1's acceptance
measures.

**Fix:** a status exchange between daemons on `forge-relay/device/1`
(the existing `StatusAsk`), every 30 s while either side has the other
marked `mine` or has pending items, plus iroh's connection-closed event as
a faster signal. State the bound in the protocol doc ("a disconnect is
seen within 60 s"), and assert it in `tests/networking.rs`.

## 6. `relay listen` has no service unit, and status doesn't say whether it runs (Medium)

`deploy/` holds only `relay-mailbox.service`. M0's acceptance asks for
the daemon to run as a service. **Fix:** `deploy/relay.service` (systemd
user unit, `Restart=on-failure`, `Delegate=cpu memory pids` ready for M2),
and `relay status` saying "listening (pid, since)" or "not running", from
whether `relay.sock` answers.

## 7. The CLI isn't ready for macOS, and CI never builds it there (Medium)

- `bin/relay.rs:116` names the device from `/etc/hostname`, falling back
  to "Linux"; a Mac has no `/etc/hostname`, so every Mac is called
  "Linux". Use `gethostname` (the `hostname` crate or `libc::gethostname`)
  on every Unix.
- The data folder is `~/.local/share/forge-relay` on macOS too; the
  native place is `~/Library/Application Support/Relay`. Low on its own,
  but decide it before the first Mac install, because moving it later is
  a migration.
- `.github/workflows/rust.yml` runs on `ubuntu-latest` only. Add a
  `macos-latest` job that builds `--features cli` and runs the core
  tests (no Swift needed), so the M1 second computer, if it is the iMac,
  is checked on every PR.
- There is no launchd plist to match the systemd unit (finding 6).
- Resource enforcement on macOS: see the platform interface in
  [resource-model.md](../architecture/resource-model.md#one-enforcement-interface).

## 8. No owner identity: the environment key has no recovery or revocation design yet (Medium)

[device-model.md](../architecture/device-model.md#the-owner) proposes
the environment key (reusing the pool authority from ixOS #514) but says
only "0600 plus an encrypted offline backup; losing both means a new
environment". Before it is built, the design needs answers to:
- **Loss:** a second, offline recovery key (printed or on a USB stick)
  that can sign "the environment key is now K2", accepted by members only
  when signed by the recovery key; without it, loss means re-enrolling
  every device by hand.
- **Theft of the key's computer:** the same recovery key revokes K1;
  members refuse statements signed by K1 after that, and statements K1
  signed after the theft time are void.
- **Revoking a device while the key holder is offline:** keep today's
  per-device revoke working, and spread it as now (introducer), so the
  key is never the only way to remove a device.
- **Expiry and clock rollback:** memberships expire and are renewed; a
  clock that goes backwards fails closed (as decided for the pool).
- **Where the key lives:** never on the iPhone (rule 5), so management
  from the iPhone signs nothing; it asks the key's computer.

Write this as a section of device-model.md before M2, build it before M5.

## 9. Resource accounting and task isolation don't exist in code (Expected)

There is no cgroup, rlimit or resource code in `crates/core`, and no
task worker. That matches the roadmap (M2 and M3) and the threat model's
known gaps, so it isn't a defect, but the design needs one change Reuben
asked for: a single enforcement interface with a Linux implementation
and an honest "can't enforce" elsewhere. That is now written in
[resource-model.md](../architecture/resource-model.md#one-enforcement-interface).

## 10. No schema backup before a migration (Low; wrong, see above)

forge-storage migrates in one transaction and refuses a file from a newer
build, which is right. But a migration that is wrong and commits cannot be
undone. **Fix:** the backup from finding 2, taken before any migration
runs, and named for the schema version (`relay-v<n>.db`).

## 11. Control socket is chmod'd after bind (Low)

`bin/relay.rs:668-669` binds `relay.sock` and then sets 0600. Between the
two, under umask 022, another local user can connect and send commands.
**Fix:** finding 1's umask and 0700 folder close it; keep the chmod as a
second guard.

## 12. `device.key` permissions aren't checked on read; the rename isn't durable (Low)

`node.rs:630-650` writes `device.key.new` as 0600, fsyncs and renames it.
It doesn't fsync the folder after the rename, so a power cut can leave no
key (a new identity on next start, and every other device then sees a
stranger). It doesn't check an existing key's mode either. **Fix:** fsync
the folder after the rename; on read, refuse (or repair and warn) a key
file readable by group or others, as ssh does.

## 13. No dependency audit in CI (Low)

The crate builds with `--locked`, which is good. Nothing checks
advisories. **Fix:** `cargo deny check advisories` (or `cargo audit`) as a
CI step for both workspaces.

## 14. One relay and one lookup server, both the maintainer's (Low)

`resolver.rs:279-280` names `relay.avedeus.ovh` and
`lookup.avedeus.ovh`. Away from home, if either is down, devices that
can't reach each other directly can't connect, and the operator sees
which devices talk (as the threat model says). **Fix for M1:** record in
the M1 real run whether the path was direct or relayed, and add one
public fallback relay (n0's) as an opt-in setting, not a default.

## 15. Notes and messages aren't re-checked against revocation before saving (Low)

Rights are read when a connection is accepted. Files re-check
(`still_takes_from`) before saving; notes and messages don't, but they
arrive within one step timeout of the check, so the window is seconds.
**Fix:** call `still_takes_from` in `note()` and `message()` too, for
consistency with rule 3 ("refused for revoked devices at once").

## What holds up well

- **Origin is the connection.** `DeviceHandler::accept` looks up rights by
  the iroh-authenticated endpoint and closes untrusted ones before
  reading anything.
- **Bounded parsing.** Every frame is read through `get_within` with a
  64 KiB cap and a timeout; property tests cover the parsers.
- **Word codes.** SPAKE2 with key confirmation, one attempt per code,
  about 31 bits of code: an attacker gets one online guess.
- **Rights re-checked during long requests** (asks, device lists, files).
- **Delivery.** Save-then-`Done`, ids kept through retries, received ids
  kept longer (45 days) than pending items (30), asserted at compile time.
- **Newer files refused.** A database from a newer build is never
  changed.
- **Keys on phones.** iOS keeps the device key only in the Keychain and
  never makes a new one when the Keychain can't be read; Android uses
  the Keystore and turns backup off.
- **The mailbox** has per-recipient and per-pass quotas, a 7-day expiry
  and a golden-file test of its item format.

## Order of work

M0 (now): 1, 11, 12, 6, 13, and the hostname part of 7. All are small and
in Relay only.
M1: 5 and 4's networking suite, then the real run (with 14's note).
Before M2: 8's design, 7's macOS CI job.
M4: 2, 3, 10 and 4's recovery suite.
