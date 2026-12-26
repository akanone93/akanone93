# USSD Provider Outage and Switch Runbook

An operator or aggregator is down, slow or refusing (`USSD-010`, `DEP-066`).

## Symptoms

- Callers get a network error, or no screen.
- `plux_ussd_requests_total` drops to zero for one adapter kind, or its error outcomes rise.
- `ListUssdAdapters` shows `ready: false` with a `problem`.

## Diagnosis

1. All operators or one? All points at Plux: check `/readyz`, Valkey and the ingress.
2. SMPP: follow [SMPP bind failures](ussd-smpp-bind.md).
3. HTTP: check the ingress logs for requests from the operator. No requests means the fault is
   before Plux. Check certificate expiry and the operator's source addresses.
4. Call the operator's contact.

## Switching provider

Switching is never automatic. You need a standby connection for the same short code, already
tested.

1. Check the standby is `ready`.
2. Call `SwitchShortCodeAdapter` with the short code, the standby connection and a reason. It
   needs `ussd.adapters.manage`, and approval where the environment asks for it.
3. Dial the code from a test number.
4. Switch back the same way when the first operator is healthy.

Running sessions on the old provider end. Callers dial again.
