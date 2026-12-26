<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: AGPL-3.0-only
-->

# USSD: what the channel shows

One app serves Flutter and USSD from the same documents. This guide covers what Studio edits for the
USSD channel. Short codes, gateways and delegates are run-time configuration and are not edited here.

## Turn the channel on

1. In the app's settings, under **USSD channel**, switch on **Use the app over USSD**. Choose the
   user-data store if a plugin keeps data on the device; switching the store later moves no data.
   The same card sets the menu title, the home menu, slow calls, consent, handoff, the app link and
   **USSD only**.
2. In a plugin, with nothing selected, open the **USSD** section and switch on **Offer on USSD**.
   There you can leave a page out, show a page on USSD only, and edit the plugin's SMS templates.

## Fix what USSD cannot show

The **Problems** tab lists every blocked element that USSD reaches. The **USSD** filter groups them
by the flow that reaches them. Under a finding:

- **Hide on USSD** leaves the element or step out of the channel.
- **Add USSD alternative** puts the smallest valid replacement in its place: a line of text for a
  widget, a message on the next screen for an action. Edit it in the JSON editor.

A fix that would not work is not offered: a page's root cannot be hidden, and a step with branches,
or whose result a later step reads, cannot be replaced by a message. Each fix is one undo step.

## The USSD section of an element

Select a widget, or open a step in the action graph. The section shows how USSD treats it, with the
reason when it is blocked, and lets you hide it, give it a short label (with the room left on a
screen) or a text shown instead, and add or remove its alternative.

## Send an SMS

`sendSms` is in the **Messaging** group of the action palette, and **Add SMS** follows a step's
success or failure branch. Choose one of the plugin's templates, then fill its parameters; leave
**to** empty to send to the person's own number. A parameter cannot read a sensitive value. The
plugin must declare the `sms` capability (`sms.anyRecipient` for another number).

## Play the app as USSD

**USSD simulator** in the canvas's action bar (or the command palette) opens a phone beside the
canvas. You need `ussd.simulate`. It plays the **saved** draft with its mock data: no API is called,
every PIN is accepted and nothing you type is stored.

1. Choose the **Operator**, whose screen limits then apply, and the person's **Language**. Both are
   optional; changing one begins the session again.
2. Enter the code and press **Dial**. Digits after the code answer the first screens: `*847*1*2#`.
3. Type a **Reply** and press Enter. **Back** and **Main menu** send the keys that the screen names,
   **Restart** dials again, **Hang up** ends, and Escape closes the panel.

Under the phone stand the characters the screen uses of those the operator allows, its page, the
elements **Not shown on USSD** with the reason (press one to select it on the canvas), and the
actions of the step. A step that asks for a PIN says that USSD cannot hide what is typed. A draft
that does not compile lists its errors instead. A session ends by itself after the app's session
lifetime.

The same session runs from a terminal with [`plux ussd simulate`](../ussd-simulator.md).
