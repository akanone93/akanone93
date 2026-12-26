# USSD Valkey Outage Runbook

Valkey holds live sessions. Without it the role fails closed (`CHN-012`, `DEP-066`).

## Symptoms

- Every session ends as unavailable (`PLX-4501`).
- The role's readiness or Valkey health fails; other roles that use Valkey are affected too
  ([replay-cache outage](replay-cache-outage.md)).

## Diagnosis

1. Check the Valkey pods or the external service, and Sentinel's view of the primary.
2. Check the network policy between the role and Valkey, the password and the certificate.
3. Check memory: an evicting or full Valkey looks like an outage.

## Fix

Restore Valkey. Sessions lost with it are gone; callers dial again. There is no memory fallback in
production, and you must not add one. Afterwards check the number of new sessions returns to
normal, and whether an action was running at the failure: retried steps use idempotency keys, but
confirm with the institution's records for money movements.
