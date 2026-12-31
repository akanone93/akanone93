<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: Apache-2.0
-->

# Watching the platform from outside

An application with a high security level can run its own watch, apart from Plux, and stop its app itself
(`SEC-145`, `SEC-146`, [ADR-0155](../adr/0155-signals-for-a-watch.md)). All calls are of `WatchService` in the
[API](../reference/api.md), except the checkpoints.

## Reading

Give the watch an access token whose only permission is `watch.read`, and `audit.read` if it also checks the audit log.

| Call | Every | What the watch checks |
|---|---|---|
| `ListReleaseRecords` | 10 to 30 s | Each `signed` manifest carries a valid signature of the targets key, and the digest of each plugin is on the owner's list |
| `SecurityAdminService.ListAuditCheckpoints` | 1 min | `sequence` never falls, and the entry at `sequence` in the watch's own copy has `entryHash` |
| `ListKeyUse` | 1 min | `previous` is the SHA-256 of the record before, `from` is its `until`, and no key signs more than usual |

Keep the identifier of the newest release record and send it as `after_id`. Records of the last two minutes come again:
ignore those whose identifier is known. Take the public keys from the root document that the app embeds, never from the
server that is being watched. An answer that does not come is a signal too.

`ListKeyUse` needs `audit.keyUse: true` in the [server configuration](../reference/server.md). Leave it off where several
organisations share an installation.

## Stopping

1. Create an Ed25519 key where the platform's people cannot reach it.
2. Somebody with `killswitch.manage` registers the public half with `RegisterStopKey` and gets the key's identifier.
3. To stop, sign the order below as canonical JSON (RFC 8785) and send both with `SubmitStopOrder`. No login is needed.

```json
{"app":"<app id>","environment":"<environment id>","issued_at":"2026-12-31T10:00:00Z","key":"<key id>","organization":"<organisation id>","scope":"plugin","target":"loans","type":"plux.stop.v1"}
```

`scope` is `plugin` with the plugin's key as `target`, or `app` with an empty `target`. An order is valid for five minutes
and works once; a later order needs a later `issued_at`. Devices obey at their next check. The key can start nothing:
switching on again needs a person with `killswitch.manage`. Practise the order in a staging environment.
