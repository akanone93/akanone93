# 0155. Signals for an independent watch, and the owner's stop key

- **Status:** Accepted
- **Date:** 2026-12-31
- **Requirements:** SEC-145, SEC-146, SEC-140, SEC-141, SRV-052

## Context and problem

An application with a high security level runs its own watch. It must notice within 60 seconds when somebody who has taken
over the platform publishes a plugin that the owner has not approved, uses a signing key unusually or changes the audit
log, and it must be able to stop the app then, without the platform's people (CR-0011).

## Considered options

1. The watch reads signed records with a credential of its own, and polls
2. The platform keeps a stream open to the watch
3. The platform sends the signals to a registered address

## Decision

Chosen option: **Option 1**, with the service `WatchService`.

- **Releases.** `ListReleaseRecords` gives every manifest that was signed, with its signatures, and the newest signed control
  document of each channel: what devices get. Records of the last two minutes come again, because two transactions can
  commit in another order than their identifiers. A record is known by its identifier.
- **Audit log.** `ListAuditCheckpoints` exists. A checkpoint is now signed each minute in which there are new entries.
- **Keys.** Each process counts its signatures by key and kind. Once a minute the worker signs a record of the time since
  the last one, with that one's hash, also when nothing was signed. The keys belong to the installation, so the records are
  off by default (`audit.keyUse`) and stay off where several organisations share one.
- **Right.** `watch.read` reads these and nothing else.
- **Stop.** A person with `killswitch.manage` registers up to four Ed25519 keys for an environment. An order is canonical
  JSON of the type `plux.stop.v1` with its organisation, app, environment, key, scope, target and time. It is at most five
  minutes old and newer than the last one of its key, so none can be sent again. It switches a plugin or the app off on
  every channel. No approval and no freeze holds it, and there is no order that starts anything.

All refusals of an order whose key, place or signature is wrong are the same, so that a stranger learns nothing.

## Consequences

- **Positive:** the watch checks signatures and needs no trust in the server's word; silence is a signal as well.
- **Negative:** somebody who holds both the server and the signing service can sign false counts. The watch still sees each
  manifest that a phone would accept.
- **Negative:** a stolen stop key can stop an app until it is revoked, and never more than that.

## Options in detail

### Option 2

A stream has to be resumed after each break, which needs the same cursor, and saves only a small call every few seconds.

### Option 3

The attacker would control the sender and the registered address. The exporter (`SEC-143`) stays for the entries.
