//! Where a trusted device is now, as the person sees it (brief PR 5,
//! examples/relay/docs/relay-m1-m2-brief.md, "Device discovery and
//! status"). Pure rules, no I/O.
//!
//! - **Nearby:** Bonjour sees it on this network now.
//! - **Reachable:** not seen on this network, but a trusted connection with
//!   it worked recently, either way (it reached this device, or this one
//!   reached it). Until the connection resolver and our relay (PRs 6 and
//!   7) can find a device away from home, that is the only evidence of it
//!   away from Bonjour.
//! - **Offline:** neither, or the last check after that connection failed
//!   (M1's status exchange: a daemon asks its owner's other devices every
//!   [`CHECK_EVERY_SECS`], so a device that went away shows offline within
//!   [`DISCONNECT_SEEN_WITHIN_SECS`] instead of five minutes). "Last seen"
//!   says when it was last reached.
//!
//! Presence is a statement about the past, never a promise: a device shown
//! as reachable may have gone a second ago. Senders still try, and the
//! outbox still waits.

/// How long a worked connection keeps a device "reachable".
pub const REACHABLE_FOR_MS: i64 = 5 * 60 * 1000;

/// How often a listening daemon checks its owner's other devices
/// (`RelayCore::check_presence`).
pub const CHECK_EVERY_SECS: u64 = 30;

/// The bound M1 states: a device that went away is shown offline by then.
/// One check interval, plus one check's worst case (a connect and an
/// answer, 10 s each), with room to spare.
pub const DISCONNECT_SEEN_WITHIN_SECS: u64 = 60;

/// Where a trusted device is now.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum Presence {
    Nearby,
    Reachable,
    Offline,
}

/// The presence of a device that Bonjour does or doesn't see (`nearby`),
/// that was last reached at `last_reached_ms` and last failed a check that
/// started at `last_failed_ms`, at time `now_ms`. The newer evidence wins.
pub fn presence(
    nearby: bool,
    last_reached_ms: Option<i64>,
    last_failed_ms: Option<i64>,
    now_ms: i64,
) -> Presence {
    if nearby {
        return Presence::Nearby;
    }
    match last_reached_ms {
        Some(t) if last_failed_ms.is_some_and(|f| f >= t) => Presence::Offline,
        // A clock that went backwards still counts as recent.
        Some(t) if now_ms - t <= REACHABLE_FOR_MS => Presence::Reachable,
        _ => Presence::Offline,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nearby_wins_then_a_recent_connection_then_offline() {
        let now = 10 * REACHABLE_FOR_MS;
        assert_eq!(presence(true, None, None, now), Presence::Nearby);
        assert_eq!(presence(true, Some(0), None, now), Presence::Nearby);
        assert_eq!(
            presence(false, Some(now - 1000), None, now),
            Presence::Reachable
        );
        assert_eq!(
            presence(false, Some(now - REACHABLE_FOR_MS), None, now),
            Presence::Reachable
        );
        assert_eq!(
            presence(false, Some(now - REACHABLE_FOR_MS - 1), None, now),
            Presence::Offline
        );
        assert_eq!(presence(false, None, None, now), Presence::Offline);
        assert_eq!(
            presence(false, Some(now + 5000), None, now),
            Presence::Reachable
        );
    }

    #[test]
    fn a_failed_check_after_the_last_connection_means_offline() {
        let now = 10 * REACHABLE_FOR_MS;
        let reached = now - 1000;
        assert_eq!(
            presence(false, Some(reached), Some(reached + 1), now),
            Presence::Offline
        );
        // Reached again after the failed check: reachable.
        assert_eq!(
            presence(false, Some(reached), Some(reached - 1), now),
            Presence::Reachable
        );
        // Bonjour still wins: it sees the device now.
        assert_eq!(
            presence(true, Some(reached), Some(reached + 1), now),
            Presence::Nearby
        );
    }
}
