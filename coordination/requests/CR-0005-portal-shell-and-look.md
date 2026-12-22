# CR-0005 One portal with two workspaces and one look

| | |
|---|---|
| From | wallet, `claude/cool-cerf-suik3f` |
| To | platform (Studio) |
| Date | 2026-12-22 |
| State | open |
| Needed before | Joint delivery to the first institution. Not before the present Studio phase is finished |

## Need

Studio and the operations portal are used by the same institution with one sign-in. The maintainer supplied a portal standard (`wallet/docs/ui/portal-ui-standard.md`) and expects one look. Studio has its own approved design today.

## Proposal

1. **Now, small:** Studio shows a switch between workspaces if the installation names a second one (`path`, `label`, `icon`, `permission`). The wallet system has the same switch. The ingress sends `/ops` to the wallet system.
2. **After the present phase:** the maintainer decides whether Studio moves to the portal standard. If yes: a plan of its own, starting with tokens (colours, type, spacing, corners), then the shell, then page by page. The canvas is excluded from the look but keeps its frame.
3. Shared rules, not shared code: Studio is AGPL-3.0, the wallet kit is proprietary. Both follow the same document. If one code base is wanted later, the kit needs a licence that fits both (a decision of the maintainer).
4. Agreed between both: names of keyboard shortcuts, place of the switch, the search dialog, notifications, the approval list, dates, numbers and money formats, sign-out.

## Not asked

No change of Studio's design during the present phase.

## Until then

The operations portal works alone under `/ops` with a link to Studio.

## Acceptance

A staff member with both rights changes the workspace without a second sign-in. A staff member with one right sees no switch.

## Answer

—

## History

| Date | By | Entry |
|---|---|---|
| 2026-12-22 | wallet | Written |
