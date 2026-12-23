# 0077. The signed control document, kill switches, mandatory updates and silent push

- **Status:** Accepted
- **Date:** 2026-10-18; revised 2026-12-23 (see [Revision](#revision-2026-12-23-forced-rollback))
- **Requirements:** `SYN-060`, `REL-060`, `REL-070`, `NFR-024`, `SEC-052`, `GOV-024`

## Context and problem

Each channel already carries an unsigned `Control` (plugin and app kill switch, mandatory update)
in `release/control.go` and `control.proto`. An unsigned kill switch is an attack surface: anyone
who can alter the response can disable a feature, or suppress one. P9 needs kill switches at every
scope (plugin, page, action graph, data source, function), mandatory updates and forced rollback
that reach online devices within 60 s at p95 (`NFR-024`), and that cannot be forged. It also
needs to be fast enough to use during an incident. The question: how is the control document
signed, refreshed, applied and kept safe when it cannot be refreshed?

## Decision drivers

- Verify before parse (`SEC-052`); a compromised transport or CDN cannot forge a switch.
- An online signing key is needed (changes must be immediate) but must be as limited as possible.
- A stale document must not silently re-enable a feature that was switched off.
- Propagation within 60 s p95 for online devices; the app keeps working offline.
- No push SDK in the runtime.

## Considered options

1. One FlatBuffers control document per app, environment and channel, signed by a new online `control` role of the update metadata, with expiry and anti-rollback.
2. Sign it with the existing `targets`/`snapshot`/`timestamp` online roles.
3. Keep it unsigned and rely on TLS and DPoP.

## Decision

Chosen option: **1** (maintainer decision Q9).

- **Document.** Kill switches (plugin, page, action graph, data source, function), each with an
  optional targeting rule; flag values per segment and running experiments with allocations
  (ADR-0079); a forced rollback (target release); a mandatory update (release ID and message key).
  Encoded in FlatBuffers, wrapped in the update-metadata envelope, signed by the `control` role
  (ADR-0004 Revision), with a version that only increases and an expiry (default 24 h,
  configurable).
- **Device.** Fetched on resume and every 5 minutes in the foreground (`SYN-060`) with
  `If-None-Match` and DPoP; verified before parsing; older versions are refused (`PLX-3102`),
  bad signatures give `PLX-3100`, an expired document `PLX-3101`. Switches apply without restart:
  pages and plugins show their fallback (`RT-022`), action graphs, data sources and functions
  fail with their documented error.
- **Fail closed for switches only.** When the document cannot be refreshed within its expiry,
  every kill switch it last carried stays in force, and so does the holding back of withdrawn
  releases ([Revision](#revision-2026-12-23-forced-rollback)). The app keeps working otherwise.
- **Mandatory update (`REL-070`).** The device activates the release before showing any Plux page
  again, behind a host-customisable `PluxConfig.updateScreen` (`PLX-3103`).
- **Forced rollback.** The device activates the named earlier release from its retained bundles;
  the anti-rollback rule allows a signed control-document rollback (`PLX-3104`) and the device
  reports `control_applied`. What the order withdraws, and how a device holds it back, is in the
  [Revision](#revision-2026-12-23-forced-rollback).
- **Silent push (Q22).** `Plux.handleSilentPush(Map payload)` triggers an immediate check; the host
  passes the payload. The server sends data-only messages with no content through the operator's
  FCM HTTP v1 and APNs credentials, held in the secret store. Off by default and listed in the
  egress list (ADR-0082).
- **Measurement.** `bench-control` times a switch change to `control_applied` on 20 emulator
  instances, with and without push.

## Consequences

- **Positive:** switches cannot be forged or silently dropped; one signed object also carries flags
  and experiments; a leaked control key can disable features but cannot ship code.
- **Negative:** an online signing key to protect and rotate (runbook); fail-closed means a long
  outage keeps a switch on until the document is refreshed; a new device poll adds server load,
  addressed by `If-None-Match` and the sizing guide.
- **Follow-up:** `schema/control.fbs` and migrations 0032 to 0033 (E3); the key-rotation runbook;
  break-glass wiring from ADR-0076.

## Options in detail

### Option 1 — a dedicated `control` role

Separates what the online key may sign. Compromise is bounded by short expiry and by the root
key staying offline (ADR-0004).

### Option 2 — reuse the existing online roles

Fewer roles, but those keys also sign release metadata; widening their use widens their blast
radius. Rejected.

### Option 3 — unsigned

Cheapest, and it is today's behaviour; it fails `SEC-052`'s intent for anything that changes app
behaviour and cannot give an auditor evidence. Rejected.

## Revision (2026-12-23, forced rollback)

The forced rollback order now also says `withdrawn_through`: the newest release it withdraws, which
is the highest sequence a device of the channel could have been offered when the order was given
(the channel's release, or a started rollout's candidate if that is higher). A release that repeats
the named one (`REL-006`) is not counted: it is the content the order asks for. The field is
additive (`BND-000`).

**Why.** With only the release to go back to, a device that had not yet fetched the bad release
installed it after the order, and so did a device already on the named release. The server also
renews the document under a new version with the same content, and a device acted on it once per
version, so it left a newer fix again: it could not tell a renewal from a new order.

**Rule on the device**, which keeps no record of its own. While the newest verified document carries
the order, a release above the named one and up to `withdrawn_through` is withdrawn:

- a device running a withdrawn release goes back to the named one if it retains it (`PLX-3104`),
  otherwise it reports `PLX-3003` and stays;
- a withdrawn release that is staged is dropped;
- a sync does not install a withdrawn release, and neither is one imported that a newer host app
  embeds (`SYN-007`), as long as the device has a release to stay on. A new installation with none,
  and a device that runs a withdrawn release and cannot go back, still take what the channel offers;
- a release above `withdrawn_through` is installed as usual, and a renewal does not take it away;
- a mandatory update to a release up to the last withdrawn one does not hold the app back while the
  order stands, since the channel need not offer such a release to every device;
- a release staged before the order was followed is dropped at the next launch, not activated;
- once the order is withdrawn, the releases it withdrew are installed again as the channel offers
  them; the device does not mark them as rejected.

Holding back continues past the document's expiry, like the kill switches (fail closed). Going back
is ordered only by a fresh document, as before. A stored document that cannot be read may have carried an order, so later releases are held back
until a check has replaced it.

Giving the same order again after a newer release reached the channel changes `withdrawn_through`,
so it is a new version and devices follow it. Giving it again with nothing newer changes nothing,
and nothing is needed. Zero (not stated) withdraws every later release until the order is withdrawn.

**While an order stands, the server does not issue a withdrawn release under a new number.** A
rollout that ends without completing repeats the named release when the one it would return to is
withdrawn, and a manual rollback to a withdrawn release is refused. The candidate of a rollout that
was running when the order was given is withdrawn too: a fix in it is published again as a new
release. The number is never taken from what devices report, since a forged report could then hold
back every update.

**Alternative considered:** leave the document as it is and let the device remember the order it
followed. Rejected: it does not know releases it was never offered, and could not follow the same
order given again within one polling interval.
