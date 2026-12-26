<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-->

# Plugins, second step: the services of the customer

## State

- Every row of "App pages" of cards, lending, savings, insights, messages, support, trust,
  consent, onboarding (incl. `agent_tools`/`register`), guard, risk, reach and migration has a page,
  except `security`/`staff_views`; so have `agent_tools`, `business_tools`, `market` and the agent
  pages of `home` and `starter`. Open rows: `wallet/scripts/plugins/open_rows.txt`.
- A page is a description in `wallet/scripts/plugins/make/desc/`, one file for each plugin.
  `python3 wallet/scripts/plugins/make/run.py wallet/plugins` writes; `--compare` is part of the check.

## Proven

- `wallet-plugins-check`: platform validation without faults, rules with wrong examples, byte compare.

## Not proven, weak

- No page has run on a device. Many pages take codes and references as typed text (ids of requests,
  products, votes) where a tap on a list row should pass them.
- Most codes are shown as the module sends them; words exist for card states only.
- Lists on detail pages that come from one call have no "more". Arabic texts are drafts.
- What waits for the platform stands under "Decisions taken here" of each module document.

## Next

- Pass ids by navigation instead of text fields; words for codes; `StatusTimeline`, charts, uploads.

## Parked

- Agent pages send no position of the phone (`fix`): the platform step is missing, the cell refuses.
- `starter/agents` lists no agent near the person: the position cannot be read.
- `market/mini_app` cannot open a mini app; `market/refer` shows no QR code of the link.
- `business_tools`: no file upload, no new supplier, order or team rights, no signed confirmation field.
- `agent_tools`: no outlet picker from the role; assistant rights and working hours are not set.
- Finer sections of each row (tabs, timelines, sheets) and plain words for codes.

## Traps

- Ids come from the place of a node, so a new node renumbers the rest of its page only.
- `words()` keys a text by its English words; two texts with one key fail the generation.
- A call that creates something uses `fetch(..., ask=...)`, never the load of a page.
