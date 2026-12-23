# CR-0004 Approvals for changes outside the platform

| | |
|---|---|
| From | wallet, `claude/cool-cerf-suik3f` |
| To | platform |
| Date | 2026-12-22 |
| State | withdrawn |
| Needed before | Configuration changes in `live` (package W1-07) |

## Need

The platform has an engine for approvals: policies, requests, decisions, conflicts of interest, step-up. The resources it can protect are a closed list in `schema/json/policy.schema.json`. The wallet system must protect changes of fees, limits, products, risk rules, connectors and releases with the same engine, so that staff have one place for decisions. Requirements `CFG` in `wallet/docs/modules/configuration.md`.

## Proposal

1. A resource kind `external` in the policy schema: `{ "kind": "external", "service": "wallet", "type": "<name>", "environment": "test|live" }`. Types are registered in the same file as the rights of CR-0003.
2. `GovernanceService.CreateExternalApproval`: service credential, type, title, link to the page with the details, SHA-256 of the content, risk class, name of the preparer, deadline. The platform stores no content.
3. The usual rules apply: number of approvers, separation of preparer and approver, step-up, expiry.
4. `GetApproval` and a watch stream return the state. The decision carries the content hash. The wallet system compares it with the content it is about to activate.
5. In the approval list of the portal, an external request opens the page of the wallet workspace that shows the difference.

## Not asked

The platform does not execute the change and does not understand it. Decisions on single customers and payments do not use this engine, because they contain customer data.

## Until then

A local adapter with the same interface and rules in the wallet system, which refuses to start in `live`.

## Acceptance

The contract suite creates a request, sees that the preparer cannot approve, approves with a second user, receives the decision with the same hash, and sees a changed content refused.

## Decisions

| No. | Question to the maintainer | Recommendation | Answer | Date |
|---|---|---|---|---|

## Delivered

—

## History

| Date | By | Entry |
|---|---|---|
| 2026-12-22 | wallet | Written |
| 2026-12-22 | wallet | Withdrawn. The wallet system needs approvals that every part can check by itself from the signatures of the staff, and has its own ([staff](../../wallet/docs/modules/staff.md)). The approvals of the platform keep protecting releases of plugins and apps, also those of the wallet system |
