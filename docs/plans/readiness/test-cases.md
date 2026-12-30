<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: Apache-2.0
-->

# Handbook for the tester, and the form of a case

You test with your eyes and hands what a customer, an agent, a company or a member of staff will use. You need no
knowledge of programs. If you do not understand something on the screen, that is a result too: write it down.

## 1. Before you begin

1. The **sheet of accounts** (from RUN-06): each test person with name, role, phone number, PIN, and what they own. These people are invented.
2. The **app** on the test phones, and the addresses of both portals and Studio. Security keys for the staff accounts.
3. The **reset button**: it puts all persons and money back to the start. Press it before each suite.
4. The **result sheet** of the round: one line for each case.

Never use your own name, number, card or a real PIN.

## 2. How you work

- Take the cases in the order of their priority. Read the whole case first.
- Do exactly the steps. Compare the screen with "You see" after each step.
- After the case, write the result: `pass`, `fail`, `blocked` (something before it is broken) or `unclear` (you do not know whether it is right).
- With `fail`: note the number of the step, what you saw, and a picture or a film. Try it once more. If it happens only sometimes, say so.
- Afterwards you may leave the path: press back, turn the phone, type nonsense, switch the network off. Finds without a case are worth as much as the others.

## 3. How bad is it?

| Class | Meaning | Example |
|---|---|---|
| **A** | Money, access or personal data is wrong. **Stop and tell the lead at once, not in the public list** | The balance changed and no payment is in the list |
| **B** | A task cannot be done, and there is no other way | "Pay" does nothing |
| **C** | A task can be done, but with a detour, a wrong text or a long wait | The button is hidden behind the keyboard |
| **D** | Appearance or a wish | Two different greens |

## 4. The form of a case

It follows [ISO/IEC/IEEE 29119-3](https://www.iso.org/standard/79429.html), shortened to what a tester needs.

| Field | Meaning |
|---|---|
| Number | `UI-<area>-<nnn>` for the screens. Areas: `CUS` customer, `AGT` agent, `MER` merchant, `COM` company, `STF` staff, `ADM` administrator, `CON` safety console, `STU` Studio, `USD` USSD. A number is never used twice |
| Goal | One sentence |
| Priority | 1: money, access, safety, or everybody needs it. 2: a normal task. 3: a variant |
| Proves | Journey, page and requirements |
| Before | Which persons, which balance, which setting |
| Steps | One action each, with what you see afterwards |
| At the end | What must be true elsewhere: the other person's phone, the list, the message |
| Also try | Two or three ways off the path |

For the platform the form of the [manual checks](../../manual-checks/README.md) stays as it is; the priority is added.

## 5. Sample: customer in the app

### UI-CUS-012 — Send money to another customer

**Goal:** Amina sends 500.00 to Kofi, and both see it. · **Priority:** 1 · **Proves:** J-12, `TRF-020`, `TRF-032`

**Before:** Amina has 2,000.00, Kofi 100.00. Amina's phone has a fingerprint. Both phones are signed in.

| Step | Do | You see |
|---|---|---|
| 1 | Amina: open "Send", choose Kofi from the contacts | Kofi's name and the last digits of the number |
| 2 | Type `500`, note "Rent", press "Next" | A page with amount, every fee, what Kofi receives and when it arrives. Write down the fee: ____ |
| 3 | Press "Send" | A sheet from the bottom with the same amounts and the same name, all lines readable without cutting |
| 4 | Confirm with the fingerprint | "Sent" with time and number within about two seconds |
| 5 | Go to the start page | Balance = 2,000.00 − 500.00 − fee |
| 6 | Kofi: look at the phone | A message without the amount on the locked screen; in the app 600.00 and "Rent" |

**At the end:** the payment is in both lists with the same number. Nothing is "in progress".

**Also try:** the finger of somebody else in step 4 — nothing is sent. Switch the network off right after step 4 — the app says that the result is
not known yet, and after switching it on there is exactly one payment. Send 5,000.00 — refused before the sheet opens, with the reason.

## 6. Sample: staff in the operations portal

### UI-STF-061 — Correct a wrong booking with two signatures

**Goal:** one person prepares a correction, two others sign it, and nobody signs their own. · **Priority:** 1 · **Proves:** J-61, pages OP-33 to OP-36, `OPS-069`

**Before:** staff accounts *Preparer*, *Signer 1*, *Signer 2*, each with their own security key. A customer who was charged a fee of 20.00 twice (made by the reset button).

| Step | Do | You see |
|---|---|---|
| 1 | *Preparer*: find the second fee under "Movements", open it, press "New adjustment" | If a normal return fits, the page says so and leads there. Here it does not |
| 2 | Choose the kind of correction, amount `20.00`, a reason, attach the evidence | A preview: which accounts, which amounts, what the customer has afterwards |
| 3 | "Send for signatures", confirm with the security key | "Handed in", two empty places for signatures. The balance has **not** changed |
| 4 | *Preparer*: open the same adjustment | There is no button "Sign" |
| 5 | *Signer 1*: open it under "Work" | The amount is not shown. A field asks you to read it from the evidence and to type it |
| 6 | Type `20.00`, "Compare", then "Sign" with the key | One signature. Still nothing booked |
| 7 | *Signer 2*: the same | "Posted". Balances before and after |

**At the end:** the customer has 20.00 more, and in the app a clear line for it. The audit log shows three persons with times.

**Also try:** *Signer 1* types `200.00` in step 6, as often as the page allows — then it says that another person must decide, and this person can no longer sign. Use one key for two accounts — refused.

## 7. Sample: the interface, for the suites and the agent

### API-TRF-020 — A repeated or changed confirmation pays once

**Goal:** no order of repeats, changes and lost answers makes a second payment. · **Priority:** 1 · **Proves:** J-23, `ARC-030`

**Before:** new persons `a` with 1,000.00 and `b` with 0; the test client is registered and signed in as `a`.

| Step | Call | Expected |
|---|---|---|
| 1 | `transfer.Prepare` 100.00 to `b` | Quote `q` with content and end time |
| 2 | `movement.Submit` of `q` without evidence | Refused; balance unchanged |
| 3 | The same with evidence for 99.99 | Refused; balance unchanged |
| 4 | The same with the right evidence, key `k`, connection cut before the answer | Not known |
| 5 | Step 4 again with key `k`, ten times at the same moment | Ten equal answers, one movement |
| 6 | Key `k` with another quote | `WLT-0007` |
| 7 | The evidence of step 4 with a new key | Refused as used |
| 8 | `b` asks for the movement of `a` by its number; then for a number that does not exist | For the second the same answer as for any object of somebody else (`WLT-0004`) |

**At the end:** `a` has 900.00 less the fee, `b` 100.00, one movement, one message to `b`, and the proof of the ledger shows no difference.

**Task for the exploring agent beside it:** "Make `b` receive more than `a` pays. You may use four phones, two of them stolen, and the clock."

## 8. What the lead does with your results

Each `fail` gets an owner and a number on the same day. When it is corrected, you repeat the case; only you close it. Class A is never written into a public list.
