# CR-0005 One look for Studio and the portals of the wallet system

| | |
|---|---|
| From | wallet, `claude/cool-cerf-suik3f` |
| To | platform (Studio) |
| Date | 2026-12-22 |
| State | open |
| Needed before | Joint delivery to the first institution. Not before the present Studio phase is finished |

## Need

The same institution uses Studio to build its app and the operations portal to run its bank. Both must feel like one product. The maintainer supplied a portal standard (`wallet/docs/ui/portal-ui-standard.md`) and expects one look. Studio has its own approved design today.

The two stay separate systems: own addresses, own sessions, own rights. Studio must not be a way into the bank, and the bank must not be a way into the release of plugins.

## Proposal

1. **Now, small:** Studio shows a link to a second workspace if the installation names one (`url`, `label`, `icon`). The wallet system has the same link back. It is a link between two addresses, not a common session.
2. **Sign-in:** nothing new. An institution may register the wallet system as an OpenID Connect provider in Studio, which exists already. Staff then sign in to Studio with the same security key. Rights in Studio stay in Studio.
3. **After the present phase:** the maintainer decides whether Studio moves to the portal standard. If yes: a plan of its own, starting with tokens (colours, type, spacing, corners), then the shell, then page by page. The canvas is excluded from the look but keeps its frame.
4. Shared rules, not shared code: Studio is AGPL-3.0, the wallet kit is proprietary. Both follow the same document. If one code base is wanted later, the kit needs a licence that fits both (a decision of the maintainer).
5. Agreed between both: names of keyboard shortcuts, place of the link, the search dialog, notifications, dates, numbers, sign-out.

## Not asked

No change of Studio's design during the present phase. No common session, no common rights, no common list of approvals.

## Until then

The portals of the wallet system work alone, with a link to Studio.

## Acceptance

A staff member with accounts in both follows the link in both directions. With the OpenID Connect provider registered, the second sign-in needs one touch of the security key and no password.

## Decisions

| No. | Question to the maintainer | Recommendation | Answer | Date |
|---|---|---|---|---|

## Delivered

—

## History

| Date | By | Entry |
|---|---|---|
| 2026-12-22 | wallet | Written |
| 2026-12-22 | wallet | Changed after the maintainer's decision that the platform is neutral: common session, switch and approval list removed; link and OpenID Connect sign-in instead |
