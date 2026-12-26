# USSD Runtime Revocation Runbook

Withdraw a server runtime that is compromised, lost or retired (`USSD-031`, `USSD-033`,
`DEP-066`). Revocation cannot be undone; the name and keys are never enrolled again.

## Before

Have another enrolled runtime ready if you can. Revoking the only one stops USSD.

## Steps

1. Find it with `ListServerRuntimes`.
2. Call `RevokeServerRuntime` with its ID and a reason. You need to be an installation
   administrator with `ussd.runtimes.manage` and a step-up. It takes effect within seconds.
3. Stop the deployment: `ussd.enabled: false`, or scale it to zero.
4. If compromised: rotate the role's Vault token or token PIN, its internal certificate, its
   database password and each operator credential it could read. Review the audit log.
5. Enrol a new runtime with new keys and a new name, then start it.

## Check

Calls of the old runtime are refused with `PLX-6309`. Confirm a test dial on the new one.
