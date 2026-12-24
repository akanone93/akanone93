<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: Apache-2.0
-->

# Working with AI

How to have screens, flows and mock data made or changed by AI in Plux Studio, how to check what it
proposes, and how to ask so that the answer is useful. An administrator has to connect a model first: see the
[AI setup guide](ai-setup.md).

AI helps you while you build. It proposes, you decide: nothing is in the draft until you accept it,
and AI never publishes, approves or releases anything (`AI-005`, `AI-044`).

## 1. Ask for something

Open the assistant with **Edit with AI** in the top bar of the plugin canvas, in the menu of a
selection, in the command palette, or with **Mod+I**. It is the pane **AI** of the Inspector.

| You want | Do this |
|---|---|
| A new screen | Choose **New screen** in the pane, describe it, **Create screen**. **From an AI prompt** in the canvas's own **New screen** dialog leads to the same place. |
| Several screens that lead to each other | **Several screens**, describe them, **Create screens**. A first screen that is still empty is filled. **From an AI prompt** in the **New plugin** dialog of the app canvas creates the plugin and asks for its screens. |
| A change to a screen | **Change**, select the screen, describe the change, **Propose change** |
| A change to some widgets only | Select them first, on one screen |
| A new flow | **Flow**, or the sparkle beside **New flow** under **Editors** › **Logic**; say what happens, and what happens when a step fails; **Create flow** |
| A change to a flow | The sparkle beside the flow in the same list |
| Mock data | **Mock data**, or **Mock data with AI** under **Data** › **Data sources**; say what the data is like, **Create mock data**. It fills the mocks of the selected screen's own data sources, or else of the plugin's; the pane names which. Without a data source there is nothing to fill. |

Below the text stands who answers: a model inside your installation, or one at a provider, to
which the request and the parts of the app it needs are sent. What is sent, and what never is, is in
the [setup guide](ai-setup.md#5-what-is-sent-and-what-is-kept). A prompt that looks as if it held a
password or a key is refused before anything is sent.

While the model works, the pane says what it does, and finished parts appear on the canvas.
**Stop** ends the request. If the connection is lost, or you close the tab, the request goes on; you
find it under **Earlier requests**.

## 2. Check the proposal

The canvas shows the plugin as it would be, with the changed widgets marked **New**, **Changed**,
**Moved** or **Removed**. Editing waits until you have decided.

- **Before** and **After** switch the canvas between the draft and the proposal. **Side by side**
  opens both next to each other, as **Screens** or as **JSON**.
- The list names every change. Choose one to see it on the canvas, and clear its box to leave it
  out: the canvas then shows the proposal without it. Changes that only work together are chosen
  together.
- A change marked **Needs your decision** touches the security of the app, for example a new
  capability, a network host, a guard, or a screen that loses its protection against screenshots. It
  is never chosen for you, and the reason stands beside it (`AI-042`).

**Accept** writes the chosen changes to the draft as one step, which **Undo** takes back. It needs the
same permission and the same editing lock as an edit by hand; if somebody else is editing a document,
Studio says so and changes nothing. If the draft was changed in the meantime, changes that no longer
fit are marked and left out. The history and the audit log say that the change came from AI.

**Reject** leaves the draft as it was. Or ask again under **Ask for something else**: "make the header
smaller" continues from the proposal, and a new one replaces it.

A proposal waits for you until it expires, 30 days after the request unless your operator chose
another time. Then the prompt and the proposal are deleted.

## 3. Ask well

- **Say what the screen is for and what is on it.** "A sign-in screen with email, password and a
  link to reset it" gives a better answer than "a nice login".
- **Name things as your app names them.** The model knows your widgets, components, design tokens,
  routes, states, data sources and translation keys. "Use the loans data source" works.
- **Ask for one thing at a time.** Several small proposals are easier to check than a large one. For a
  new plugin, have the screens made first and refine each one after.
- **Select what you mean.** With widgets selected, only those change.
- **Leave out personal data and secrets.** A description does not need them.

## 4. What AI does not touch

The app's security profile and settings, approved capabilities, environments, telemetry, push and
the native catalogue (`AI-042`); texts and themes, for now; and whole documents are never deleted.
A result is checked by the same rules as an edit by hand. What does not pass is sent back to the
model up to three times, and is never shown as a proposal if it still fails (`AI-002`, `AI-003`).

## 5. When there is no answer

| What you see | What it means |
|---|---|
| "This organisation does not use AI" | An administrator has not allowed it: **Administration › AI** |
| "No model does this yet" | No tested model is chosen for this kind of request: **Administration › AI** |
| "Your role does not include AI on this app" | You need the permission `ai.use` |
| "There is no proposal", with a list of what was still wrong | The model did not get it right in three attempts. **Edit the request**: say it in smaller steps, or ask an administrator for a stronger model |
| The quota is used up | Requests per hour, or tokens per day or month. The pane shows how many requests of this hour are used |

In a terminal, `plux ai page`, `plugin`, `graph` and `mock` ask for the same, `plux ai refine` for a
change of a proposal, and `plux ai accept` or `reject` decides; see the
[CLI reference](../reference/cli.md).
