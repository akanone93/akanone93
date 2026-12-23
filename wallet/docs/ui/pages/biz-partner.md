# Pages: Partner

Common behaviour, meaning of the rows and navigation: [business portal](../business-portal.md). Rules behind the pages: [marketplace](../../modules/marketplace.md). A partner sees only the own record, versions, payments and requests (`MKT-120`); customers appear only as the number that this partner has for them.

### BP-64 Partner

`/partner` · Overview · `company.partner.view`

| | |
|---|---|
| Reads | `market.GetPartner`, `market.GetHealth`, `market.ListVersions`, `market.ListDataRequests` |
| Shows | State of the partnership with the next review; figures against the agreed service levels as `CapBar`: availability, errors, payments that succeed, complaints; mini apps with their version and share; what waits for the partner: requests to delete data with their end, a review that asks for something; contract, agreement on data, limits |
| Actions | "Change the contacts" `market.PutContacts` (`phone`) with `company.partner.create`; a figure opens its hours |
| Rules | The figures are the same that the staff of the institution sees (`MKT-065`). The page says at which value a mini app is stopped by itself, and how far away it is (`MKT-021`). |

### BP-65 Become a partner

`/partner/apply` · Steps · `company.owner`

| | |
|---|---|
| Reads | `business.GetAccount` with `company.user` |
| Steps | What a partner can offer and what it must keep to · Services and data that will be asked for, each with its reason · Contacts for incidents and complaints · Contract and agreement on data as documents · Accept · Check, with the day until which an answer comes |
| Actions | "Apply" `market.ApplyAsPartner` (`phone+`) |
| Rules | A partner who takes payments needs a merchant record; the page leads to BP-61 first (`MKT-004`) |
| Faults | `WLT-2201`: the missing items, each with its step. `WLT-2202`: opens BP-64 |

### BP-66 Mini apps

`/partner/apps`, `/partner/apps/:id` · Dossier · `company.partner.view`

| | |
|---|---|
| Reads | `market.GetPartner`, `market.ListVersions` |
| Sections | Overview: name, kind, what customers may be asked for, age limit, opening hours, addresses · Versions with state and share · Stops: by whom, when, why, and what is needed to go on |
| Actions | "New mini app", "Change" `market.PutMiniApp` with `company.partner.create`; "Stop" `market.StopMiniApp` (`phone`) with `company.partner.approve` |
| Rules | "Stop" acts within a minute for all customers. The page says before that only the institution can start it again, with two of its staff (`MKT-020`) |

### BP-67 Version

`/partner/versions/:id`, `/partner/versions/new` · Record · `company.partner.view`

| | |
|---|---|
| Reads | `market.GetVersion` |
| Shows | `StateTrack`: handed in, checked, reviewed, rolled out; result of each automatic check with the line of the finding; `Checklist` of the review with the remarks; difference to the version in use: texts, addresses, data asked for; share of customers with errors and payments beside the version before |
| Actions | "Hand in" `market.SubmitVersion` with `company.partner.create`; "Begin the rollout", "Next step" `market.StartRollout`, "Stop this version" `market.StopMiniApp` (`phone`) with `company.partner.approve` |
| Rules | A finding says what was found, where, and what helps. "Next step" stands only after the time of the step and is not proposed while errors are above those of the version before. Each change goes through the review, also one word (`MKT-014`) |
| Faults | `WLT-2225`: "This version has not been approved yet" |

### BP-68 Partner payments

`/partner/payments` · List · `company.partner.view`

| | |
|---|---|
| Reads | `market.ListPayments` |
| Shows | Requests for payment, refunds and charges under a mandate |
| Filters | State, kind, mini app, period, own reference |
| Columns | Time, own reference, amount, state, given back, customer number |
| Actions | "End this mandate" `market.EndMandate` with `company.partner.approve` |
| Rules | A refund is started by the server of the partner, because it belongs to an order there. The state "In progress" stays until the money has moved; nothing here says "paid" before (`MKT-045`) |

### BP-69 Requests to delete data

`/partner/data-requests` · List · `company.partner.view`

| | |
|---|---|
| Reads | `market.ListDataRequests` |
| Shows | Customers who have withdrawn their consent, by the end of the time |
| Filters | State |
| Columns | Customer number, data concerned, asked on, until, state |
| Actions | None. The server of the partner confirms the deletion with `market.ConfirmDeletion` |
| Rules | An overdue request stands at the top with what follows: the partner can be suspended (`MKT-036`) |

### BP-70 Partner statement

`/partner/statement` · Record · `company.partner.view`

| | |
|---|---|
| Reads | `market.GetStatement` |
| Shows | One period as `Waterfall`: payments, refunds, charges, tax, what is paid out; the lines; payouts with their day |
| Filters | Period, mini app |
| Actions | "Load as file" |
| Rules | The sum equals the movements and the payouts of BP-57 (`MKT-064`) |

### BP-71 Keys and test area

`/partner/keys` · Dossier · `company.partner.view`

| | |
|---|---|
| Reads | `market.GetPartner`, `market.GetTestArea` |
| Sections | Keys: name, fingerprint, valid until, last used, from which address · Test area: addresses, own keys, test customers with what each shows: pays, refuses, has too little money, withdraws consent · Interface description with examples in the version in use |
| Actions | "New key", "End the key" `market.RotateKey` (`phone+`) with `company.partner.approve`; "Put the test area back" `market.ResetTestArea` with `company.partner.create` |
| Rules | A new key waits for a second person of the partner; ending one needs one person (`MKT-120`). The page takes only public keys (`PRT-550`). The test area carries the badge "Test" everywhere and cannot reach a real customer or real money (`MKT-015`) |
