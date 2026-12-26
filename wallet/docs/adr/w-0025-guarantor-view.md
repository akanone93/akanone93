<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-->

# W-0025 What a guarantor sees before the answer

**Status:** Accepted, 2026-12-26. The maintainer left the choice to research of the standard.

## Context

`LND-104` asks that a guarantor sees amount, instalments and liability before accepting. No operation showed them, so guarantors were refused.

Laws and codes ask for the view before the signature:

- Australia: a guarantee is not enforceable unless the guarantor got the credit contract before signing ([Legal Aid Queensland](https://www.legalaid.qld.gov.au/Find-legal-information/Work-and-money/Money-and-debt/Consumer-credit-and-guarantees)).
- New Zealand: the guarantor gets the disclosure of the borrower and the terms of the guarantee before it is given ([Community Law](https://communitylaw.org.nz/community-law-manual/chapter-26-credit-and-debt/guarantors/your-rights-as-a-guarantor)).
- Portugal: the guarantor may have the information sheet and the draft contract before concluding ([Banco de Portugal](https://clientebancario.bportugal.pt/en/node/11746)).
- The Australian banking code of 2025 adds a talk apart from the borrower and a limited liability ([Ashurst](https://www.ashurstperkinscoie.com/en/insights/navigating-the-new-banking-code-of-practice-key-changes-you-need-to-know/)).

These were read as search results; the pages themselves could not be opened. No rule on a waiting time or on withdrawing was confirmed. Those two below are our own choice, and each country pack has to be checked by a lawyer of that country.

## Decision

1. New operation `lending.GetGuarantee`: caller `customer`, approval `session`, only with the invitation code or for a guarantee of the own party.
2. **Who:** the first eligible person who opens a code is bound to it; for everybody else, and for a wrong, used or ended code, the answer is the same. Tries are limited for each person and phone. The code is kept as a keyed hash only and ends with the offer.
3. **What is always shown:** masked name of the borrower, amount, currency, instalments with dates, total to pay, yearly cost, the most the guarantor can ever owe, when it is asked for, how to withdraw, and the documents of contract and guarantee.
4. **What is never shown:** income, score, reasons of the decision, other loans, balances, contacts. The borrower sees what the guarantor will see before the code is made, and making the code is the consent.
5. **Binding:** `AnswerGuarantee` takes the hash of exactly the version that was shown. Another version is refused and must be shown again. An acceptance ends when amount, instalments or liability change.
6. **Limit:** a guarantee without a highest amount does not exist.
7. **Settings**, all by country and institution, so that no rule of a place is fixed in the code:

| Setting | Default | Bounds | Changed by |
|---|---|---|---|
| `lending.guarantorWait`: time between the first full view and an acceptance; declining is always possible at once | 24 h | 0–7 d | Four-eyes |
| `lending.guaranteeShare`: highest liability as a share of what the loan costs in total | 100% | 1–100% | Four-eyes |
| `lending.guarantorDocuments`: documents that must be opened before an acceptance | contract, guarantee | at least the guarantee | Four-eyes |

8. **Withdrawing:** an accepted guarantor may withdraw until the payout is submitted; the offer then ends.

## Consequences

- `LND-104`, §6, §8, §9 of `lending.md` and the interface change together with the code. Until then guarantors stay refused.
- A talk of a member of staff with the guarantor, where a country asks for it, is a step of the review and not part of this decision.

**Clarification (2026-12-26):** after the payout a new schedule releases the guarantor only if it ends later or costs more. One that shortens or lowers the loan keeps the guarantee, and the liability never rises above the one shown.
