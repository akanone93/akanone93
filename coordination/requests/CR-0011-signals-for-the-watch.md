# CR-0011 Signals for an independent watch

| | |
|---|---|
| From | wallet, `claude/cool-cerf-suik3f` |
| To | platform |
| Date | 2026-12-22 |
| State | open |
| Needed before | Watch of the wallet system in `live` (package W1-10) |

## Need

An application with a high security level runs its own independent watch ([watch](../../wallet/docs/modules/watch.md)). It must notice within 60 s when somebody who has taken over the platform releases a plugin that the application's owner has not approved, uses the signing key unusually, or changes the audit log. The platform has the facts; it needs a way to give them out that the owner can check without trusting the platform's server.

## Proposal

1. **Releases.** A read-only stream for one app and environment: each signed release metadata as it is published (version, digests of all plugins, signatures, time, rollout, stop). It is what phones receive, so no new format is needed; the stream only spares polling. Service credential with only this right.
2. **Audit checkpoints.** The signed checkpoints of `SEC-141` are delivered to a registered address at least every minute while there are entries, with the number of entries and the hash of the chain. The exporter of `SEC-143` already carries the entries.
3. **Use of keys.** For each signing key: number of signatures in the last minute by type (assertion, device token, release), as a metric with a signed record each minute.
4. **Stop.** The application's owner can register a public key whose signed order stops an app, a plugin or a mini app at once, without a session in Studio. Only stop, never start.

## Not asked

No knowledge of what the watch does with the signals. No new rights inside the platform.

## Until then

The watch reads the published release metadata like a phone, every 30 s, and compares it with the approved list. Audit entries arrive through the existing export. A stop uses a service credential with only the right to stop.

## Acceptance

A release signed with a valid key but missing in the owner's list is reported in less than 60 s. A removed audit entry is noticed with the next checkpoint. A signed stop order closes a test plugin in less than 60 s; the same key cannot start anything.

## Decisions

| No. | Question to the maintainer | Recommendation | Answer | Date |
|---|---|---|---|---|

## Delivered

—

## History

| Date | By | Entry |
|---|---|---|
| 2026-12-22 | wallet | Written |
