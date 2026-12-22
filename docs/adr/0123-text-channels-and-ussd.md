<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: Apache-2.0
-->

# 0123. Text channels: one design, a class per element, USSD first

- **Status:** Accepted (maintainer, 2026-12-22, with the P17 plan; decision record D-2 to D-7, D-23)
- **Date:** 2026-12-22
- **Requirements:** `CHN-001`–`CHN-008`, `CHN-028`, `CHN-032`, `USSD-001`, `USSD-015`–`USSD-018`
- **Revises:** [ADR-0006](0006-modular-monolith-with-roles.md) (the role `ussd`), [ADR-0010](0010-layered-widget-model.md) (channel classes in descriptors)

## Context and problem

Many people the apps built with Plux serve have a phone without data, or no smartphone. USSD
reaches every GSM handset. A second product for it would mean building every flow twice and
keeping both in step. How can one design serve widgets and text menus, and stay honest about
what a keypad cannot do?

## Decision drivers

- Nothing is authored twice, and one signed release serves every channel.
- No silent loss: a user of a text channel never misses something that matters without the
  developer having decided so.
- Later channels (SMS, messaging services, voice) must not need a redesign.
- Gateway traffic and its faults must not reach Studio, the API or device sync.

## Considered options

1. **A text channel of the same documents, with a class per element and channel.**
2. A separate USSD flow type with an editor of its own.
3. Deriving menus from the Flutter layout by heuristics.

## Decision

Chosen option: **1**.

- **Classes.** Each widget and action descriptor carries `channels.<channel>` with a class:
  `native`, `silent`, `mapped` (with the name of the mapping) or `blocked` (with the reason).
  A generator writes the class tables for the compiler, the executor and Studio, and fails when a
  descriptor has no class. A disputed element is `blocked`, the safe default.
- **Mappings** are a closed list: `title`, `text`, `paged-text`, `option`, `menu`, `choice`,
  `input`, `screen`, `line-next-screen`, `pin-step`, `sms-link`, `sms-content`, `sca`. An `input`
  mapping names its type. A native element that shows something names its form from the same list,
  so that the renderer reads one table.
- **Channel settings.** App, plugin, page and node have an optional `channels.ussd` object. Being
  document fields, the settings are validated, compiled and signed. They never change what a
  device renders.
- **Blocked elements** are computed on the graph of what a channel can reach, not on the
  document, so that an element behind a hidden button is no problem. The fixes are "hide on this
  channel" and "alternative for this channel".
- **Bundle.** A plugin's bundle holds channel data only when the plugin is enabled on the channel, so
  other plugins keep their bytes. Features only a text channel needs are listed in the bundle's
  `ChannelSettings.features`, apart from `required_features`: a device neither reads them nor
  refuses a release for them. Pages of the channel only are listed there too, so a device has no
  such page.
- **Document version.** The fields are optional and change the meaning of no existing document, so
  `schemaVersion` stays 1.0.0, as for each additive field since P1.
- **Screen model.** The executor yields a title, text blocks, one input or a list of choices, and
  an end flag. The USSD renderer splits it into numbered screens within the budget of the encoding.
- **Role.** `ussd` is a role of `plux-server` with a gateway ingress of its own, under the layering
  rule L-8. A single-node installation may run it in the same process.

## Consequences

- **Positive:** most pages need no work for USSD; a second text channel is a renderer and an
  adapter; the compiler, not a customer, finds what a keypad cannot do.
- **Negative:** each new widget or action needs a class and, when mapped, vectors; the action
  engine exists twice (ADR-0124).
- **Follow-up:** P12 generates and respects the classes; P13 classifies the payment actions.

## Options in detail

Option 2 is how USSD is usually built. Each change to a flow would be made twice, and approvals
would have to compare two products. Option 3 gives menus nobody can predict: a visual change
could reorder them.
