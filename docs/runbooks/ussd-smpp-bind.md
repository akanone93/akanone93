# USSD SMPP Bind Failure Runbook

The role cannot bind, or keeps losing the link to an operator's SMPP centre (`DEP-066`).

## Symptoms

- Log lines `SMPP bind failed` or `SMPP connection lost`, with the adapter ID and an attempt count.
- `/readyz` fails if no adapter is connected.

## Diagnosis

1. Read the `error` of the log line.
2. Refused credentials: check `systemId` and `password` with the operator. Update them with
   `UpdateUssdAdapter`; while the connection serves a code, the change is approved.
3. Network: check `ussd.smpp` in the chart lists the host and port, the firewall, and that the
   operator has your source address.
4. TLS: check `tls`, `tlsServerName`, `tlsCa` and certificate expiry.
5. Too many binds: the operator may limit them. Instances times `connections` must stay inside it.

## Fix

Correct the cause. The role retries with growing pauses, so no restart is needed. Do not restart
repeatedly: an operator may block an account that binds too often. If the outage is the
operator's, [switch provider](ussd-provider-outage.md).
