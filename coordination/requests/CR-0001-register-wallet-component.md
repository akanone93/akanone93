# CR-0001 Register the wallet system in the platform documents

| | |
|---|---|
| From | wallet, `claude/cool-cerf-suik3f` |
| To | platform |
| Date | 2026-12-22 |
| State | delivered |
| Needed before | First code in `wallet/` (package W0-01) |

## Need

The repository now contains a second product part. The platform's specification and product context do not know it. A session that reads only them could treat `wallet/` as a mistake, or build wallet functions inside the platform.

## Proposal

1. `docs/requirements.md` §2.1 (or the section that lists the parts of the repository): one paragraph: "The folder `wallet/` holds a separate product, the wallet system, which uses Plux through its published contracts. It has its own specification, `wallet/docs/`. Plux never depends on it. The non-goal that the Plux Server stores no end-user data (§3.2) is unchanged."
2. `docs/requirements.md` §33 (repository layout): the rows `wallet/` and `coordination/`.
3. `docs/engineering/product-context.md`: two sentences with the same content and a link to `wallet/docs/overview.md`.
4. `docs/engineering/workflow.md`: one line in the session start: "Read the open requests addressed to the platform in `coordination/requests/`."

`make spec-lint` and `make docs-site` pass.

## Not asked

No requirement of the platform changes. No phase plan changes.

## Until then

The root `AGENTS.md` carries one row and one reading step that name the new folders. The documents in `wallet/` stand alone.

## Acceptance

A search for `wallet/` in the three documents finds the texts, and the checks pass.

## Decisions

| No. | Question to the maintainer | Recommendation | Answer | Date |
|---|---|---|---|---|
| D1 | May the wallet session make these entries itself, because the first step needs them? Asked in the conversation of the wallet session | Yes | Yes | 2026-12-23 |

## Delivered

Made by the wallet session on `plux3_cld`: `docs/requirements.md` §2.1 and §33, `docs/engineering/product-context.md` §4, `docs/engineering/workflow.md` §2. As proposed; the session start names the command of the letter box instead of the folder.

## History

| Date | By | Entry |
|---|---|---|
| 2026-12-22 | wallet | Written |
| 2026-12-23 | wallet | Entries made on the word of the maintainer. Nothing left to do for the platform |
