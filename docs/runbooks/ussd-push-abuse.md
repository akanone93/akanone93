# USSD Push Abuse Runbook

Callers get pushes they did not ask for, or a push looks like phishing (`USSD-029`, `DEP-066`).
This runbook follows the plan; check it against the build.

## Symptoms

- Complaints from customers or the operator.
- A rise of push requests, or of refusals `PLX-6308`.

## Steps

1. Switch the push sub-feature of the app off. All push sub-features are off by default.
2. Find the source in the audit log: the app, the plugin and who requested it.
3. Check consent, quiet hours and the limit `ussd.pushPerNumberPerDay`. Lower the limit.
4. If a plugin abused the capability `ussd.push`, withdraw it and roll back the release.
5. If a PIN was asked for by a push you did not send, treat it as an incident: tell the
   institution and the operator, and lock the affected numbers as the institution's rules say.
