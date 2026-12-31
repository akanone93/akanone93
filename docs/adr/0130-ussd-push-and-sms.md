<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: Apache-2.0
-->

# 0130. USSD push, SMS and sendSms: off by default, templates only

- **Status:** Accepted (maintainer, 2026-12-22, with the P17 plan; decision record D-18, D-25, D-26; plan L-19)
- **Date:** 2026-12-22
- **Requirements:** `USSD-029`, `USSD-030`, `CHN-027`, `CHN-030`

## Context and problem

A gateway can open a session on somebody's phone and send an SMS. Both are useful for receipts and
approvals, and both are what fraud looks like.

## Decision drivers

- Nobody learns to type a PIN into a screen that appeared by itself.
- An app must not become a relay for spam.
- Messages cost money.

## Considered options

1. **Each use off by default, separately approved, bound to consent, templates and limits.**
2. One switch for push and free text for SMS.
3. No push.

## Decision

Chosen option: **1**.

- **Push** has three uses, each with its own switch and approval: a confirmation of what the user
  has just started, a prompt started by the server, and a PIN inside a push. Every screen begins with
  the app's registered name. A PIN is asked only within `ussdPushPinWindowSeconds` of an action of the
  user; the window is zero under `maximum`.
- Consent per number, quiet hours, a daily limit per number and an audit entry apply to every push.
- **SMS** goes through the app's adapter. Templates are declared in the plugin, translated like other
  texts and compiled; parameters are PXL values. Bodies are not kept after delivery; metadata are.
- **`sendSms`** runs on every channel. On a device it calls `MessagingService.SendSms` with DPoP and
  names a template and its parameters, where the SMS settings of the environment allow phones (off by
  default); the token exchange then issues the person's token for `plux:messaging`. The recipient is the person's own verified number. Another
  recipient needs the capability `sms.anyRecipient`, its approval, and `smsAnyRecipient` of the profile.

## Consequences

- **Positive:** a compromised device can at most send the app's own templates to its own number.
- **Negative:** more to set up before the first push.

## Options in detail

Option 2 is simpler and gives an attacker with one permission everything. Option 3 leaves receipts
and approvals to each customer.
