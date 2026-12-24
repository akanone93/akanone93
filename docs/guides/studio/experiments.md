<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: Apache-2.0
-->

# Experiments and Flags

An experiment varies part of an app for a share of devices and measures which variant wins. A
feature flag is a typed value with a default and values per segment. The model, the statistics
and the command line are in [Rollouts and experiments](../rollouts-and-experiments.md).

## Create an experiment

1. On the plugin canvas, select the widgets to vary and choose **Create experiment from
   selection**, or open **Experiments** and choose **New experiment**.
2. Walk the steps **Target**, **Variants**, **Allocation**, **Targeting**, **Metrics** and
   **Schedule**:
   - *Target*: the experiment key (a lower-case letter, then letters and digits, such as
     `ctaLabel`) and its subject: a **Page**, a **Component subtree**, a **Prop value**, a **Flow**
     or a **Plugin version**. A key that breaks the rule is said on this step, and **Next** waits
     until it is fixed.
   - *Variants*: exactly one **Control** and any number of others. *Allocation*: shares in percent
     that add up to 100, and a **Holdout in percent**.
   - *Targeting*: **Audience segments** and **Attribute conditions**.
   - *Metrics*: the primary metric event and its kind (**Share of subjects** or **Mean of a
     property**), the direction of **Improvement**, **Guardrail events**, and the **Subjects per
     variant before a result**.
3. **Create experiment**. Studio marks the fields to fix; a draft over the segment, condition or
   metric limits is refused ([limits](../../reference/limits.md)). Creating registers the
   experiment for the environment and writes its document into the app's draft
   (`experiments/<key>.experiment.json`). For a **Component subtree** started from a selection,
   each selected widget is wrapped in a **Variant** node: the widget itself is the control, and
   every other variant starts as a copy of it. If the files cannot be written, Studio says so
   with the server's reason; the experiment stays registered.

## Design the variants

A Variant shows its control on the canvas. Select it to see its experiment in the inspector's
**Conditions**, and pick an arm (**Control** or a variant's name) to draw that arm instead; what
you change on the canvas then changes that arm. **Layers** lists every arm under its Variant, by
name, so a widget in an arm that is not drawn can still be selected. An arm itself cannot be
deleted, wrapped or moved out of its Variant — a Variant keeps its control and each variant its
experiment names — but everything inside an arm can. A **Prop value** experiment binds the prop
to `experiment.<key>.<prop>`, which you write in the JSON editor for now.

## Run it and read the result

An experiment is *Draft*, *Running*, *Stopped* or *Concluded*. **Start experiment** and **Stop
experiment** change its state. **Results** shows, per variant, the subjects, share or mean, the
difference from control, the interval, the p-value and a verdict: *Improved*, *Worsened*,
*Inconclusive* or *Guardrail tripped*. If the observed split differs from the plan, Studio shows a
**sample ratio mismatch** warning: do not trust that result until you find the cause.

**Ship this variant** creates a publish job with your **Release label**, so the winner goes through
the same checks and approvals as any release ([publishing](publishing.md)).

## Feature flags

**Feature flags** lists the flags of the environment. A flag has a key, a **Type** (*Boolean*,
*Number*, *String* or *JSON*), a **Default value** and **Values per segment**: the first segment a
device belongs to decides, and devices in none get the default. **Save flag**, **Edit** or
**Delete**.
