<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-->

# W-0038 One payment for several sellers is a container of shop payments

**Status:** Accepted on 2027-01-02, under the rule of the maintainer that open questions follow the documents and then the usual way of the industry.

## Context

`PMT-090` to `PMT-096` ask for one confirmation over several sellers, the whole sum reserved first, and a movement of its own for each seller. Nothing says what the customer signs, who holds the reserved sum, and which part knows the basket. Platforms for several sellers solve it in two ways: the platform takes the whole sum and pays the sellers later, or one approval carries separate payments to each seller.

## Decision

1. **Separate payments, one approval.** The shop system never holds the money of other sellers. Taking it would make it a payment institution, and a failure of the platform would take the money of the sellers with it.
2. **A basket is a container** ([proofs](../contracts/proofs.md) §5) of 2 to 20 items of the type `merchant_payment`. Each leaf names the seller by its registered name and the amount. The person signs the root, the number and the total. The guard can check every item alone, as it does for the files of companies, and learns nothing new.
3. **The engine reserves the total when it takes the container**, in one entry for all items. An item draws its part from that reserve. The end of an item without success frees exactly its part, once. Nothing is left reserved after the last item has ended.
4. **Limits and `risk` see the total before the reserve**, so that a basket cannot be used to stay below a limit for single payments. Each item is then decided alone.
5. **`merchants` keeps the agreement** of a shop system: which sellers it may name, until when, signed by each seller. `payments` asks for it at the quote and again before the container is handed in. A seller who is not active, or whom the agreement does not name, refuses the whole basket before anything is signed (`PMT-096`).
6. **`payments` keeps the basket.** A seller is told of its own item like of any other payment. The number of the basket and the other sellers stand in no answer, event or receipt for a seller or for the shop system of one seller (`PMT-095`).
7. **Refunds stay what they are:** a refund belongs to the item and is begun by its seller (`PMT-094`). Nobody can give back "the basket".
8. The function is off until the institution switches it on ([W-0035](w-0035-answers-and-four-products.md)).

## Consequences

- The engine opens containers for a person, called by `payments`; until now only `business` has them. It is asked for with a request of the coordination branch.
- A basket can end in part. The customer sees each seller with its result, and which seller was not paid (`PMT-093`). A shop that sells only complete baskets gives back the parts itself.
- More than 20 sellers need a new confirmation content that a person can still read on a phone.

## Rejected

| Way | Why not |
|---|---|
| The shop system takes the sum and divides it | Money of others in its hands; a refund and a dispute have the wrong partner |
| One movement with many receivers | One refusal would refuse all; a receipt would show the others |
| One approval for a sum, divided later | The person would not have seen whom they pay |
