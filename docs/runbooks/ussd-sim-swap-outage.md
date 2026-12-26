# USSD SIM-Swap Source Outage Runbook

The adapter cannot say whether a caller's SIM was swapped (`USSD-024`, `DEP-066`). This runbook
follows the plan; check it against the build.

## Symptoms

- Sensitive actions are refused with `PLX-6303`, or
- the source errors while actions go on, depending on `ussdSimSwapUnknown`.

## What the setting does

| `ussdSimSwapUnknown` | Unknown answer |
|---|---|
| `allow` | The action goes on |
| `limits` | Only within reduced risk limits |
| `deny` | Refused |

A known swap inside `ussdSimSwapBlockHours` is always refused (`PLX-6302`).

## Steps

1. Ask the operator about their SIM-swap service.
2. Do not loosen the setting to restore service without the risk owner's written decision. A
   loosening of a security setting is audited.
3. Tell support that callers see a refusal, not a fault of their PIN.
4. When the source is back, restore the setting you changed and review the sensitive actions made
   while it was unknown.
