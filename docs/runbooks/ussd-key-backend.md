# USSD Key Backend Outage Runbook

Vault or the hardware security module is down, so the role cannot sign its calls or open content
keys (`USSD-032`, `DEP-066`).

## Symptoms

- The role logs signing or key-agreement errors and cannot fetch new releases.
- Confidential bundles cannot be opened (`PLX-6050`).
- Releases already in memory may keep serving until their data expires.

## Diagnosis

1. Vault: is it sealed or unreachable? Is the role's token expired or short of a right on the
   runtime keys?
2. PKCS#11: is the helper running and its socket there? Is the token logged in? Does the
   agreement key have `CKA_DERIVE`, and was the helper given `--agreement-key`?
3. A message that the helper is too old means: upgrade the helper with the server.
4. Check the network path to Vault (`networkPolicy.extraEgress.ussd`).

## Fix

Restore the backend or renew the token. Do not copy a key into a file or a Secret to get running.
If a key is lost, make new keys and [rotate the runtime](../operations/ussd.md#enrolling-a-runtime);
if it may be exposed, [revoke](ussd-runtime-revocation.md) it.
