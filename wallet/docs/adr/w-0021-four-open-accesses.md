<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-->

# W-0021 End of a payout account, sign-in of the console, first entry of a PIN, content of events

**Status:** Accepted, 2026-12-25. The maintainer left the four decisions to the leading session after an analysis against the documents.

## Context

While building, four places were refused or left as they were, because a document was missing a word or said two things. Each of them decides who may do something or where data of a person goes.

## Decision

1. **End of a payout account.** `settlement.EndPayoutAccount` is called by `merchants` and `agents` with the pass of the owner ([proofs](../contracts/proofs.md) §2.4). `settlement` checks the pass itself: person, role of the owner, operation, account and time. No PIN and no second person: taking away is never refused (`GRD-014`). The money stays with the owner in `2210`; a new account needs the full confirmation and its waiting time. The owner is told at once on every channel. Staff use `guard.EndDestination`. No setting makes the end harder or easier.
2. **Sign-in of the safety console.** `watch.BeginSignIn` and `FinishSignIn` have the caller `public` with `none`, as those of `staff`: nobody is signed in before them. They answer only on the networks of the console and only to a security key of the watch's own list (`SAF-064`), with a limit of tries for person and network. `EndSession` asks `session`. `watch.PutRoot` takes a root only for a chain of the part that the certificate names. `watch.VerifyRange` answers the second place by its own certificate and gives hashes only.
3. **First entry of a PIN.** The PIN service reads a content only through the library of proofs. The second reader in `guard/pin`, which accepted `phone_add` with `hash` outside a registration, is removed (`IDN-115`, proofs §2.3).
4. **Content of events.** `card.issued` loses the masked number and `consent.privacyRequestFinished` the file reference; `ARC-071` stays strict without an exception.
   - A new operation `card.GetMasked` gives `messages`, and nobody else, the kind and the last four digits of one card by its ID. `messages` keeps them only in the finished message. If no answer comes, the message leaves in time with a neutral word for the card (`MSG-005`).
   - `messages` gets no access to requests of privacy. It says that the file is ready; the app reads it with the session of the customer (`consent.GetPrivacyRequest`).

## Consequences

- A thief of an unlocked phone can stop payouts to an account, and cannot take money. The owner sees it at once.
- The check of a pass uses the copy that the part has; it adds no call to another part. A message about a card adds one read by ID.
- Personal data does not enter the event stream, its archive or its copies, so nothing has to be deleted there.

## Alternatives considered

| Alternative | Why not |
|---|---|
| PIN or approval for the end of an account | A person with a locked PIN could not protect the money |
| Trust `merchants` that the owner has asked | A module that is taken over could end every account |
| Masked number stays in the event with an exception | Every exception weakens the check, and events are copied and kept for long |
| `card.Get` or `consent.GetPrivacyRequest` for `messages` | Both give far more than the message needs |
