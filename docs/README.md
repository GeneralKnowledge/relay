# Relay docs

Start with the [roadmap](roadmap.md) and the
[architecture overview](architecture/overview.md). The older pages below
came from ixOS with their history. They stay at these paths and move into
the folders when they are next changed.

## Architecture

- [Overview](architecture/overview.md): the environment, six subsystems, the daemon, the protocols
- [Device model](architecture/device-model.md): identity and membership
- [Resource model](architecture/resource-model.md): capacity and enforced limits
- [Execution model](architecture/execution-model.md): tasks and the scheduler
- [Network architecture](relay-network-architecture.md)
- [Design principles](relay-open-ended-design-principles.md)
- [Look and feel](relay-design.md), [design spec](design/RELAY_DESIGN_SPEC.md)

## Protocol and subsystems

- Delivery: [outbox](relay-delivery-outbox.md), [reliable delivery](relay-reliable-delivery.md), [unified delivery](relay-unified-delivery.md)
- Connectivity: [away from home](relay-away-from-home.md), [encrypted mailbox](relay-mailbox.md)
- Membership: [My Devices](relay-my-devices.md), [capabilities and permissions](relay-capabilities.md)
- Capabilities: [sites](relay-web.md), [group chats](relay-groups.md), [messaging](messaging.md), [one messaging security model](relay-chat-on-relay.md)
- Transfers: [transfer journey](relay-transfer-journey.md), [stage 0 spike](relay-stage0-spike.md)
- Platforms: [Android](relay-android.md)

## Security

- [Threat model](security/threat-model.md)
- [Engineering audit, December 2026](audit/engineering-audit-2026-12.md): defects with fixes and the milestone each blocks
- [Audit, November 2026](relay-audit-2026-11.md)
- [Product and architecture review, November 2026](relay-review-2026-11.md)

## Roadmap and history

- [Roadmap: M0 to M5](roadmap.md)
- [Moving out of ixOS](migration/ixos-extraction.md)
- Earlier plans: [platform plan](relay-platform-plan.md), [transfer plan](relay-transfer-plan.md), [M1/M2 brief](relay-m1-m2-brief.md), [Chat merge](relay-chat-merge.md), [Chat demo](chat-demo.md), [rooms protocols](relay-rooms-protocols.md)
- Directions and ideas: [future directions](relay-future-directions.md), [personal computing network](relay-computing.md), [foundations study](relay-foundations-study.md), [Relay Social](relay-social.md)
