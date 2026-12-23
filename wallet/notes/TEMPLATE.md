# W0-00.0 Title of the step

Copy of `wallet/notes/TEMPLATE.md`, saved as `wallet/notes/w0-00-0.md`. Every text in angle brackets is replaced; a section without content says "none". A note with an angle bracket left counts as incomplete ([DLV-011](../docs/build-plan.md)).

| Field | Value |
|---|---|
| State | `claimed` |
| Side | <A, B, W, R, M, T, S or N> |
| Branch | `feat/w0-00-0` |
| Author sessions | <address or name of each session that has written on this branch, with date> |
| Reviewer session | <address or name, or "not needed: only Low rows"> |
| Reviewed with another model | <yes, or no with the reason> |

| State | Meaning |
|---|---|
| `claimed` | The branch exists at the remote; work has begun |
| `open` | The session has ended before the step was finished. What is missing stands under "For the next session" |
| `in review` | `make wallet-check` passes; the review session may start |
| `complete` | All findings of the review are closed; the step may be merged |

## Built

<What exists now that did not exist before, in at most ten lines, with crates and folders.>

## Proven

| Command | Result | Commit |
|---|---|---|
| <`make wallet-check`> | <result as printed> | <commit> |

Not verified: <what was not run, and why>

## Rows that stay `WIP`

| Row | Missing code | Step that brings it |
|---|---|---|
| <ID of the row> | <code, for example E> | <number of the step> |

## Rows of other steps that were touched

| Row | Reason |
|---|---|
| <ID of the row> | <reason> |

## Breach analysis

<"The row of `engine` is unchanged", or what changed in it and why.>

## Choices made while building

<Choices that the documents leave open and that a neighbour could need, each with its reason. A choice that changes a requirement does not belong here but into the procedure of [conventions](../docs/conventions.md) §7.>

## For the next session

<What a session must know that continues here or builds on this step: missing parts, traps, unfinished thoughts.>

## Questions and requests

<Questions for the maintainer; requests sent, as CR-0000.>
