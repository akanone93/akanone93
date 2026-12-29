<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-->

# Two sessions build the wallet system

**Since 2026-12-29 the tasks and rules of [finish.md](finish.md) count.** This file explains orders and helpers;
where the two differ, `finish.md` holds.

The maintainer split the work on 2026-12-24 between two sessions under different accounts. Each has
one area, one branch and one list of orders: [money.md](money.md) on `feat/wallet-money`,
[people.md](people.md) on `feat/wallet-people`. They meet only in the repository.

## Drafts

Everything under `drafts/` is no part of the product: no gate compiles, tests or ships it, and its
manifests end in `.draft` so that none takes it for a crate.

## Start (once)

1. Read `AGENTS.md`, `wallet/AGENTS.md`, this file and the file of your area. Nothing else in full.
2. `git fetch origin <branch of the area>`, then check that branch out.
3. `mkdir -p ~/.claude/agents && cp wallet/scripts/orders/agents/*.md ~/.claude/agents/`. If the type
   `wallet-builder` is not offered yet, use `general-purpose` with the model Sonnet and put the text
   of `wallet-builder.md` before the launch text.
4. Docker must run: `docker ps`, else `setsid nohup dockerd >/tmp/dockerd.log 2>&1 </dev/null &`.

## The loop

1. Take the next order of the list. If it has no file yet, write it with
   `wallet/scripts/orders/mk.py <order> <worktree> <module> "<migrations>" auto <steps> <<'X'`: from
   standard input come three to eight attacks that the tests must try, then `@note` and `@api` lines.
   See the existing files in `orders/`.
2. `wallet/scripts/orders/order.sh <order>` makes the worktree and `/tmp/wallet-orders/<order>.md`.
3. Start a helper: type `wallet-builder`, model Sonnet, effort `high` for money, sign-in, rights and
   signatures, otherwise `medium`. Launch text: "Your rules, order and everything you need stand in
   /tmp/wallet-orders/<order>.md. Read it with `cat`, carry it out completely, report in at most 5
   lines." At most 6 helpers at once, one order for each module at a time.
4. A helper has finished: merge its branch `work/…` into the branch of the area, run the tests of the
   module there (`wallet/scripts/orders/t.sh -f <crate>` in `wallet/backend`), push, start the next
   order at once. What it left out comes FIRST in the next order of the module. Weak spots go into
   [../notes/open-findings.md](../notes/open-findings.md).
5. `cargo clean` in the worktree of a finished module when the disk runs short.

## Working together

- Edit only the modules of your area. A need in the other area is one line in the table "Needs" of
  your area file; the other session reads it when it merges.
- After every third merge: `git fetch origin <other branch>` and merge the commit that stands in its
  area file under "Last green". Write your own there after each push whose tests pass.
- Numbers of migrations are fixed in the lists, so they never collide. After a merge that touches
  registers: `make wallet-registers`, then `make wallet-registers-check`.

## Rules of the maintainer

- Quality and security first, never weakened to get a test green. Then speed. Save tokens.
- Independent reviews are parked until the functions of a group are built; nothing is dropped, and no
  real money moves before `open-findings.md` is empty and the reviews are done.
- Push only to the branch of your area and `coordination`. Never to `main`, never force, never
  `--no-verify`, no pull request, no work on CI.
- Who may do what, signing, PIN, sessions, approvals and new libraries are decided by the maintainer:
  stop and ask in one short question. Three rules wait for an answer and stay refused: `PTY-093`,
  the purpose `permit` of `IDN-078`, callers of `consent.SubmitPart`.
- Neutral product for every country: no names of countries, banks or persons in code.
- Report in percent and in very few, plain words: rows `WIP` or `DONE` of 2,512
  (`grep -rhE "^\| .[A-Z]{3}-[0-9]+.*\| (WIP|DONE) \|$" wallet/docs | wc -l`).
