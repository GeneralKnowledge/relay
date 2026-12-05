//! M1's acceptance, in one process: two trusted devices, a cut link, and
//! recovery with no re-pairing (roadmap M1, audit 2026-12 findings 4 and
//! 5). The cut is the real thing for a peer: the other device's process
//! goes away, and later comes back on the same key and data.

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use relay_core::presence::DISCONNECT_SEEN_WITHIN_SECS;
use relay_core::{CodeSend, NearbyDevice, Presence, RelayCore};

fn block_on<F: std::future::Future>(future: F) -> F::Output {
    forge_runtime::block_on(future)
}

fn device(dir: &Path, name: &str) -> Arc<RelayCore> {
    RelayCore::with_default_servers(
        dir.join(name).to_string_lossy().into_owned(),
        name.into(),
        relay_core::RelayServers::default(),
    )
    .unwrap()
}

fn eventually(what: &str, check: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while !check() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Closes `core` and waits until nothing holds it.
fn cut(core: Arc<RelayCore>) {
    core.shutdown();
    let closing = Arc::downgrade(&core);
    drop(core);
    eventually("the core to close", || closing.strong_count() == 0);
    std::thread::sleep(Duration::from_millis(300));
}

/// A desktop and a laptop that made one code transfer and trusted each
/// other, as two computers in M1 do.
fn trusted_pair(dir: &Path) -> (Arc<RelayCore>, Arc<RelayCore>, String, String) {
    let desktop = device(dir, "desktop");
    let laptop = device(dir, "laptop");
    let file = dir.join("hello.txt");
    std::fs::write(&file, b"hello").unwrap();
    laptop
        .send_with_code(file.to_string_lossy().into_owned())
        .unwrap();
    eventually("a code", || {
        matches!(laptop.code_send_status(), CodeSend::Waiting { .. })
    });
    let CodeSend::Waiting {
        code,
        port,
        endpoint_id,
        ..
    } = laptop.code_send_status()
    else {
        unreachable!()
    };
    block_on(desktop.receive_with_code(code, vec![format!("127.0.0.1:{port}")], endpoint_id))
        .unwrap();
    eventually("the laptop's trust offer", || {
        laptop.trust_offer().is_some()
    });
    let on_desktop = desktop.trust_offer().unwrap();
    let on_laptop = laptop.trust_offer().unwrap();
    block_on(desktop.trust_device(on_desktop.endpoint_id.clone())).unwrap();
    block_on(laptop.trust_device(on_laptop.endpoint_id.clone())).unwrap();
    (
        desktop,
        laptop,
        on_laptop.endpoint_id,
        on_desktop.endpoint_id,
    )
}

/// Tells `core` where `other` is, as Bonjour would.
fn sees(core: &RelayCore, other: &RelayCore) {
    let service = block_on(other.device_service()).unwrap();
    core.devices_nearby(vec![NearbyDevice {
        endpoint_id: service.endpoint_id,
        addresses: vec![format!("127.0.0.1:{}", service.port)],
    }]);
}

fn presence_of(core: &RelayCore, id: &str) -> Presence {
    core.devices()
        .into_iter()
        .find(|d| d.endpoint_id == id)
        .expect("a listed device")
        .presence
}

#[test]
fn a_cut_link_is_seen_on_both_sides_and_recovers_without_pairing_again() {
    let dir = tempfile::tempdir().unwrap();
    let (desktop, laptop, desktop_id, laptop_id) = trusted_pair(dir.path());
    // Both listen, as `relay listen` does. Bonjour finds each for the
    // other once; their first exchange tells each where the other can be
    // reached, and from then on Bonjour sees nothing.
    sees(&laptop, &desktop);
    sees(&desktop, &laptop);
    block_on(laptop.device_status(desktop_id.clone())).unwrap();
    block_on(desktop.device_status(laptop_id.clone())).unwrap();
    laptop.devices_nearby(vec![]);
    desktop.devices_nearby(vec![]);

    // Connected: each check reaches the other, both ways.
    block_on(laptop.check_presence()).unwrap();
    block_on(desktop.check_presence()).unwrap();
    assert_eq!(presence_of(&laptop, &desktop_id), Presence::Reachable);
    assert_eq!(presence_of(&desktop, &laptop_id), Presence::Reachable);

    // The link goes: the desktop's process is gone.
    cut(desktop);
    let started = Instant::now();
    let changes = block_on(laptop.check_presence()).unwrap();
    let took = started.elapsed();
    assert_eq!(presence_of(&laptop, &desktop_id), Presence::Offline);
    assert_eq!(changes.len(), 1, "{changes:?}");
    assert_eq!(changes[0].endpoint_id, desktop_id);
    assert_eq!(
        (changes[0].was, changes[0].now),
        (Presence::Reachable, Presence::Offline)
    );
    // Within the stated bound, counting a whole check interval before it.
    assert!(
        took + Duration::from_secs(relay_core::presence::CHECK_EVERY_SECS)
            <= Duration::from_secs(DISCONNECT_SEEN_WITHIN_SECS),
        "a check took {took:?}"
    );

    // While it's away, a message waits in the laptop's outbox.
    let waiting =
        block_on(laptop.send_device_message(&desktop_id, "while you were out".into())).unwrap();
    assert_eq!(waiting.status, chat_core::MessageStatus::Queued);

    // The desktop comes back on the same key and data: no pairing, no
    // code, nothing asked of the owner.
    let desktop = device(dir.path(), "desktop");
    assert!(desktop.devices()[0].trusted);
    block_on(desktop.device_service()).unwrap();
    assert!(desktop.trust_offer().is_none());

    // The laptop's next check sees it, and what waited goes at once.
    let changes = block_on(laptop.check_presence()).unwrap();
    assert_eq!(presence_of(&laptop, &desktop_id), Presence::Reachable);
    assert_eq!(
        changes.iter().map(|c| (c.was, c.now)).collect::<Vec<_>>(),
        vec![(Presence::Offline, Presence::Reachable)]
    );
    eventually("the waiting message on the desktop", || {
        !desktop.device_messages(&laptop_id).unwrap().is_empty()
    });
    eventually("the message sent on the laptop", || {
        laptop.device_messages(&desktop_id).unwrap()[0].status == chat_core::MessageStatus::Sent
    });
    // Exactly once, however many checks and retries ran.
    block_on(laptop.check_presence()).unwrap();
    std::thread::sleep(Duration::from_millis(500));
    let got = desktop.device_messages(&laptop_id).unwrap();
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].body, "while you were out");

    // And the desktop sees the laptop too, by its own check.
    block_on(desktop.check_presence()).unwrap();
    assert_eq!(presence_of(&desktop, &laptop_id), Presence::Reachable);
}

/// A device with nobody trusted has nothing to check and nothing to say.
#[test]
fn a_check_with_nothing_trusted_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let alone = device(dir.path(), "alone");
    assert!(block_on(alone.check_presence()).unwrap().is_empty());
}
