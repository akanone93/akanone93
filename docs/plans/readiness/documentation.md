<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: Apache-2.0
-->

# Stage 3: documents for people

This stage opens with gate **G2**: only then do pages, words and procedures stand still. It ends with gate **G3**. What
exists today was written for builders; this stage makes the set for everybody else.

**Form:** four kinds ([Diátaxis](https://diataxis.fr/)), never mixed on one page: a lesson to learn it, a guide for one task, a table to look things up, and a text
that explains why. Short sentences, one action for each step, the words of the screen, a picture where the screen is not obvious. Pictures are made by a script from
the test system, so that a new version makes them again.

| ID | Task | Owner | After | Size | State | Rows |
|---|---|---|---|---|---|---|
| DOC-01 | Plan of the set: readers, tables of contents, words, tool, pictures | DOCS | early D-19 | M | open | — |
| DOC-02 | Manual for customers of the wallet, app and USSD | DOCS | G2 DOC-01 | L | open | — |
| DOC-03 | Manual for agents and for merchants | DOCS | G2 DOC-01 | L | open | — |
| DOC-04 | Manual for companies, business portal | DOCS | G2 DOC-01 | L | open | — |
| DOC-05 | Manual for staff, one part for each duty | DOCS | G2 DOC-01 | XL | open | — |
| DOC-06 | Manual for administrators and for the safety console | DOCS | G2 DOC-01 | L | open | — |
| DOC-07 | Handbook for running the wallet: installation, day, change of version, recovery, leaving | DOCS | G2 DOC-01 | L | open | QLT-063 |
| DOC-08 | Guide for partners and connections: interface, webhooks, files, banks | DOCS | G2 DOC-01 | L | open | — |
| DOC-09 | Manual for designers in Studio, with AI and USSD | DOCS | G2 DOC-01 | L | open | — |
| DOC-10 | Guides for developers of the platform, checked by a newcomer | DOCS | G2 DOC-01 | L | open | DX-001 DX-002 HST-034 |
| DOC-11 | Reference of all interfaces and settings, made from the source | DOCS | G2 DOC-01 | M | open | — |
| DOC-12 | Security and compliance pack | P-SEC | G2 DOC-01 | L | open | — |
| DOC-13 | Presentation set: overview, architecture, answers, demonstration | DOCS | DOC-02 DOC-05 DOC-09 DOC-12 | M | open | — |
| DOC-14 | Languages, read by native speakers | DOCS | DOC-02 DOC-03 DOC-04 DOC-05 D-22 | L | open | — |
| DOC-15 | Each manual followed by somebody who did not write it | TESTER | DOC-02 DOC-03 DOC-04 DOC-05 DOC-06 DOC-07 DOC-08 DOC-09 DOC-10 DOC-11 | L | open | — |

## Details

### DOC-01 — Plan of the set

**Do:** for each reader one page: who they are, what they want to do, in which order; the table of contents of each manual; one list of
words for both products (`wallet/docs/glossary.md`, spec Appendix); a style page; the script for pictures; where it is published (D-19). It may begin
early, because it changes no code. **Done when:** the maintainer has agreed to the tables of contents.

### DOC-02 — Manual for customers

**Content:** first steps; sign-in and PIN; send, ask, pay a bill, pay in a shop, airtime; cash at an agent; cards; saving; loans; limits and fees; family;
language and large text; *what to do when*: phone lost, wrong payment, strange call, locked, no connection; the emergency stop; the USSD menu on one page. Each of the 17
plugins has its part. The 50 most frequent questions become the help pages of the app (point 42 of the launch checklist).
**Done when:** three people who have never seen the app reach each goal with the manual alone.

### DOC-03 — Agents and merchants

**Agents:** registration, float, cash-in, cash-out, customers without a smartphone, mistakes, commission, end of the day, fraud at the counter. **Merchants:** shop, till, code, link, refund, payout, dispute.
A one-page card for the counter for each.

### DOC-04 — Companies

Users and rights, two approvers, salary file with its format, invoices, suppliers, connection of own software, statements, when a user leaves. All 78 pages of the business portal.

### DOC-05 — Staff

One part for each duty, written along the working day and not along the menu: help line, fraud, checks of customers, disputes, reconciliation, finance, products, agents, merchants, branches. Each part: *your
day, your queues, each case step by step, what you may not do, when to call whom*. All 132 pages. The same texts become the help inside the portal (`OPS-093`).

### DOC-06 — Administrators and safety console

Persons, roles, keys, releases of settings, emergency access; the console: read the state, stop, rebuild, lift a stop. All 12 pages of the console, with a printed copy for the case that nothing works.

### DOC-07 — Handbook for running the wallet

**Now:** six instructions exist and mark open steps. **Do:** remove each **Open**, add the runbooks, the plan of a week, a month, a year. **Done when:** a person who did not write them installs, updates, restores and
closes a cell with them.

### DOC-08 — Partners and connections

First call in ten minutes, sign-in of a partner, consent, payments, webhooks with a sample that checks the signature, test area, errors; for the institution: how to connect the core, a card processor, a network, an SMS provider.

### DOC-09 — Designers in Studio

**Now:** 14 guides exist. **Do:** one lesson from an empty app to a published one; guides for each area against the final screens; AI; USSD; release and approval; what each message means.

### DOC-10 — Developers

**Do:** the quick start with a person who has never seen Plux, measured from an empty folder to a page on a phone: ten minutes. Check every example in the guides by running it. Upgrade and support policy.

### DOC-11 — Reference

Made from the source, never by hand: calls of both products, errors, events, settings with bounds, permissions, file formats. **Done when:** the build fails if a call has no description.

### DOC-12 — Security and compliance

White paper for each product; the table from each rule to its evidence; the mappings that are missing: data protection, digital resilience, accessibility, card data; the answers an auditor asks for; the report of the outside
test in a form that may be shared.

### DOC-13 — Presentation set

Two pages for a decision maker; twenty pages for an architect; a demonstration of 15 minutes with script and prepared persons; frequent questions of banks; what is not included. **Done when:** somebody who did not build it gives the demonstration.

### DOC-14 — Languages

English first; then the languages of D-19. A machine may draft, a native speaker reads every text about money, security and law.

### DOC-15 — Followed by somebody else

The tester or a guest follows each manual on the test system and marks where they stop. **Done when:** no step needed a question.
