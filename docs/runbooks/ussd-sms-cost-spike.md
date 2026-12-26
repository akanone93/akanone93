# USSD SMS Cost Spike Runbook

SMS volume or cost rises without reason (`CHN-027`, `DEP-066`). The SMS parts follow the plan;
check them against the build.

## Symptoms

- The provider's bill or counters jump.
- Refusals `PLX-6313` or limit errors rise.

## Diagnosis

1. Which app and template? Use the audit log: it holds metadata, never message bodies.
2. Many different numbers, or other recipients than the caller? That needs the capability
   `sms.anyRecipient`; check which plugin has it.
3. Long or non-GSM texts use several segments each.
4. A new release that sends more than before?

## Fix

1. Withdraw the capability, or roll back the release.
2. Lower the limits `sms.perNumberPerDay`, `sms.perAppPerMinute` or `sms.segmentsPerMessage`.
3. To stop at once, disable the connection (`UpdateUssdAdapter` with `enabled: false`); this
   also stops its other traffic.
4. Report abuse to the operator.
