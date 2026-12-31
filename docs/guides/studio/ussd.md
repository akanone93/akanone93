<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: Apache-2.0
-->

# Text channels (USSD)

The sidebar's **Text channels** area holds the pages for USSD. You need `ussd.view` to open them;
each change needs its own permission, and Studio asks for your security key when the server wants
a fresh confirmation.

## Short codes

1. **Short codes** › fill in the code (without star and hash) and the country, then **Register short
   code** (`ussd.shortcodes.manage`).
2. **Prove ownership** shows what to dial from a phone of the operator. Dial it, then **Reload**.
   An installation administrator may instead use **Confirm by operator** with a reference, such as a
   contract number.
3. An installation administrator decides under **Installation** › **Short code approvals**. A refusal
   needs a note.
4. **Switch provider** connects the code to a connection (`ussd.adapters.manage`). For a live code
   the change waits for an approval; the page links to the request.
5. **Release** gives the code up.

## Routes and the organisation menu

Open **Routes** beside a code. Choose **One app** or **A menu of apps**. For a menu, add apps, give
the menu a title and each entry a label per language, hide entries, and reorder them by dragging or
with the move buttons. The preview shows the menu as it will be numbered. **Sub-codes** lead to an
app, a plugin or a page. **Save** applies at once, without a release. An entry the server refuses
says why on the entry. If someone else saved first, **Reload** shows their version.

## Connections

**Connections** lists each connection and its health. Choose a **Provider profile**, fill in its
fields, the allowed networks and the region, then **Create connection** (`ussd.adapters.manage`).
The callback path is shown only once: give it to the provider. A secret is never shown again; leave
it blank when you edit to keep it. An edit may wait for an approval. An endpoint outside the
installation's data-residency region carries a warning (PLX-6312) and still works.

## Channel settings

Choose an app and environment to **Pause USSD for this app** and write what people are told
(`ussd.manage`).

## Exceptions

Choose an app and environment to see the exceptions that let an app under the `maximum` profile act
on USSD. **Request exception** takes the factors a session must have, optionally the guards, a reason
and an end date (`ussd.exceptions.request`). The page warns that an exception lowers the security
profile. Another person approves it; **Revoke** ends it, with a reason.

## Delegates

Set up the **Auth delegate** and **Storage delegate** of an app (`ussd.manage`): an HTTPS endpoint or
a Plux Function, server roots, client certificate and region. A private key is written only and never
shown; leave it empty to keep it. **Allow private and loopback addresses** is off by default; turn it
on only when the institution is reached over a private network, such as a VPN. An endpoint outside the data-residency region carries a warning.
For the auth delegate, add and retire the institution's PIN and approval keys, and **Run test**. The
test carries no real PIN; never type one.

## User-data store

Choose per app where plugins' stored data lives on text channels: hosted by Plux or held by the
institution. The page lists the plugins that use device storage. Switching moves no data. USSD must
be turned on in the app's settings first.

## Text sessions

Usage per day and channel for the last 30 days, and drop-off by screen from a funnel of the app
(create it under **Analytics**). With `ussd.debug`, allow a test number for some hours and watch the
events of its sessions, with the same redaction as device sessions.

## Push

Each use of network-initiated USSD has its own switch (`ussd.push.manage`): confirmations, prompts
from the app's server, and a PIN inside a push. Set the registered name and the quiet hours, then
**Save**. Switching on waits for another person's approval; save again after it is given. The page
shows the consent, rate-limit, quiet-hour and PIN rules in force.

## Server runtimes

For installation administrators with `ussd.runtimes.manage`. Paste the enrolment request that the
`ussd` role prints, name the runtime, tick the apps it may serve and **Enrol runtime**. **Details**
shows the key generations and lets you change the apps, rotate the keys with a new request, or
**Revoke runtime** with a reason. Revoking is final: the runtime stops serving its apps at once.
The apps offered are those of the organisation you are in; apps of other organisations in a
runtime's scope are kept as they are.

## Not yet in Studio

The connection test and the data-residency region have no API that Studio can call yet; set the
region in the server's configuration.
