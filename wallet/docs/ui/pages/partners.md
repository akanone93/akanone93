# Pages: Agents, Merchants, Companies, Partners

Common behaviour, meaning of the rows and navigation: [operations portal](../operations-portal.md). Rules behind the pages: [agents](../../modules/agents.md), [merchants](../../modules/merchants.md), [business](../../modules/business.md), [marketplace](../../modules/marketplace.md).

### OP-20 Agents

`/agents`, `/agents/outlets` · List · `wallet.agent.view`

| | |
|---|---|
| Reads | `agent.ListAgents`, `agent.ListOutlets` |
| Shows | Two views with the same filters: agents, and outlets with a map beside the table. The map draws outlets by state; a cluster names its number |
| Filters | State, class, region, super-agent, training that ends within 30 days, float below the threshold, no visit for longer than the plan |
| Columns | Agents: name, class, state with reason, outlets, float of all outlets against the threshold as `CapBar`, next step. Outlets: number, public name, place, state with end date, opening hours today, float, cash class, last service |
| Actions | Opens OP-21 or OP-22. "Enter an application" `agent.Apply` (`S1`) with `wallet.agent.review`, for a person whose identity is proven. "Plan a visit" for selected outlets opens OP-23 with them |
| Rules | The map comes from the institution's own tiles or a listed map connector and sends no name of an agent. The table holds everything that the map shows |

### OP-21 Agent

`/agents/:id`, `/agents/:id/:section` · Dossier · `wallet.agent.view`

| | |
|---|---|
| Reads | `agent.GetAgent`, `agent.ListOutlets`, `agent.ListVisits`, `agent.GetFloat`, `agent.GetCommission`, `agent.GetStatement`, `risk.ListCases` |
| Shows | `SubjectBar` with public name, class, state, contract version, super-agent, float with prediction |
| Sections | Overview: `StateTrack` from application to active with the open step, warnings of supervision with the figure and its threshold · Outlets · Float: `BandChart` of 30 days, deposits and withdrawals, rebalancing requests · Commission: earned, tax, paid, taken back, by service and day · Persons: assistants with rights and limits, without private contact data · Contract, training, visits, deposit · Cases |
| Actions | "Suspend" `agent.SetAgentStatus` (`S0`) with a reason, which names the effect on all outlets; "Lift the suspension" `agent.SetAgentStatus` (`S2`); "Approve the contract" `agent.ApproveContract` (`S2`); "End the agreement" `agent.Terminate` (`S2`); "Add an outlet" `agent.AddOutlet` (`S1`) |
| Rules | Ending shows the list of what must be settled first: float, open hand-overs, commission, deposit, with amounts. The page does not offer a payout; the module makes it after the settlement |
| Phone | For visits: overview, outlets and persons are reachable without scrolling sideways |

### OP-22 Outlet

`/outlets/:id` · Record · `wallet.agent.view`

| | |
|---|---|
| Reads | `agent.GetAgent`, `agent.ListOutlets`, `agent.GetCashBook`, `agent.GetFloat`, `agent.GetHandOver` |
| Shows | Number and code as printed; place with the permitted distance as a circle; opening hours; bound phones; persons on shift; today's cash book: opening count, entries, expected and counted, difference; hand-overs of the last 7 days by state; reports of customers |
| Actions | "Suspend", "Open again" `agent.SetOutletStatus` (`S0`; lifting `S2`); "Correct the record" `agent.UpdateOutlet` (`S1`); "Move" `agent.RequestOutletMove` (`S1`), decided with `agent.DecideOutletMove`; "Remove the phone", "Bind a phone" `agent.BindDevice` (`S1`); "New sticker" `agent.ReplaceOutletCode` (`S1`), after which the old code is void |
| Rules | A move shows the old and the new place on one map with the distance, and which outlets lie within 200 m. The evidence of one hand-over opens with a reason, because it contains a customer's messages |

### OP-23 Visits

`/visits`, `/visits/:id` · List · `wallet.agent.visit`

| | |
|---|---|
| Reads | `agent.ListVisits` |
| Filters | Mine, planned day, kind (approval, routine, complaint, move), region |
| Columns | Day, outlet, place, kind, reason, result |
| Shows | On opening: what to check for this kind, earlier results, pictures |
| Actions | "Record the visit" `agent.RecordVisit` (`S1`) with result for each point, pictures, place and note |
| Rules | Place and time are taken from the device and shown before saving. A visit recorded more than `agent.maxDistance` from the outlet is accepted, but marked |
| Phone | Made for the phone on the road. Without a connection the entries stay in the open page, which says "Not saved yet" and saves as soon as the server answers; nothing is written to the storage of the phone (`UIX-042`) |

### OP-24 Merchants

`/merchants` · List · `wallet.merchant.view`

| | |
|---|---|
| Reads | `merchant.ListMerchants` |
| Filters | State, kind, category and its class, region, reason, name waiting for approval |
| Columns | Public name with logo, kind, category, shops and tills, received in 30 days, share of disputes, state with reason |
| Actions | Opens OP-25 |

### OP-25 Merchant

`/merchants/:id`, `/merchants/:id/:section` · Dossier · `wallet.merchant.view`

| | |
|---|---|
| Reads | `merchant.GetMerchant`, `merchant.GetReport`, `merchant.ListDisputes`, `merchant.ListKeys`, `merchant.ListWebhooks`, `risk.ListCases` |
| Shows | `SubjectBar` with public name, category, state, fee plan, time of settlement |
| Sections | Overview: `StateTrack`, received against the usual band, methods as `ShareBar`, share of refunds and disputes with their thresholds · Shops and tills on a map and as a table · Persons with role and refund limit · Settlement: paid out, on the way, held back with reason · Disputes with deadline and evidence · Access of software: keys by fingerprint with last use, web addresses with the state of their deliveries · Contract and name |
| Actions | "Restrict", "Suspend" `merchant.SetStatus` (`S0`); "Lift" `merchant.SetStatus` (`S2`); "Approve the contract" `merchant.ApproveContract` (`S2`); "Decide about the name" `merchant.ApproveName` (`S2`); "End the merchant" `merchant.Close` (`S2`) |
| Rules | The name check shows similar names of others and reserved names beside the new one, with the logo at the size that a payer sees. A secret of a merchant is never on the page |

### OP-26 Companies

`/companies` · List · `wallet.business.view`

| | |
|---|---|
| Reads | `business.ListAccounts` |
| Filters | State, mode (one owner, team), region, "no usable administrator", "users not confirmed" |
| Columns | Name, mode, users, wallets, orders that wait, state with reason |
| Actions | Opens OP-27 |

### OP-27 Company

`/companies/:id`, `/companies/:id/:section` · Dossier · `wallet.business.view`

| | |
|---|---|
| Reads | `business.GetAccount`, `business.ListUsers`, `business.ListOrders`, `business.GetOrder`, `business.ListFiles`, `business.GetFile`, `business.GetAudit` |
| Shows | `SubjectBar` with name, mode, state, wallets. The page serves help and checks: staff see how an order stands, never the content of a salary file |
| Sections | Overview: orders by state, files in progress, last administrator changes · Team: users with rights, group, last review; the rule in force as a sentence for each amount band · Orders with votes and time left · Files with lines by result · Record of actions, exported only with OP-106 |
| Actions | "Suspend" `business.SetAccountStatus` (`S0`); "Restore" `business.SetAccountStatus` (`S2`); "Name a new administrator" `business.ResetAdministrator` (`S2`) with `wallet.business.reset` |
| Rules | Staff cannot create, change, approve or withdraw an order, and the page says so in the empty place of these actions. A new administrator is offered only while none is usable; the page then shows the document of the organisation, its registered owners, and who will be told |

### OP-28 Partners

`/partners` · List · `wallet.market.view`

| | |
|---|---|
| Reads | `market.ListPartners` |
| Filters | State, kind of mini app, next review within 30 days, stopped, health |
| Columns | Name, mini apps, version in use with its share of customers, health against the promised level, complaints per 10,000 openings, next review, state |
| Actions | Opens OP-29 |

### OP-29 Partner

`/partners/:id`, `/partners/:id/:section` · Dossier · `wallet.market.view`

| | |
|---|---|
| Reads | `market.GetPartner`, `market.ListVersions`, `market.GetHealth`, `market.ListPayments`, `market.ListDataRequests`, `market.GetStatement`, `market.ListAccess` |
| Shows | `SubjectBar` with name, state, contract end, next review, stop button at the right edge |
| Sections | Overview: health as `MinuteStrip`, errors and complaints against the stop thresholds, open duties of the partner · Mini apps and versions with their share as `ShareBar`; a version opens OP-30 · Payments and refunds by customer number, never by person · Data: scopes asked, shares given, deletions open with their deadline · Contract, contacts for incidents, limits · Statement |
| Actions | "Stop now" `market.StopMiniApp` (`S0`) for a version, a mini app or the partner; "Start again" `market.ResumeMiniApp` (`S2`); "Suspend", "Restore", "End" `market.DecidePartner` (`S2`); "Stop using this key" `market.RotateKey` (`S0`) |
| Rules | "Stop now" shows before the click how many customers have the mini app open and that payments already sent will finish. The effect is followed on the page until all sessions are closed |

### OP-30 Review of a version

`/partners/:id/versions/:version` · Change · `wallet.market.review`

| | |
|---|---|
| Reads | `market.GetVersion`, `market.ListVersions`, `market.GetPartner` |
| Shows | `Diff` against the version in use: texts, addresses, scopes, device functions, size; result of each automatic check as `CheckLadder`; the mini app in a frame of the test area with test customers; checklist of [marketplace](../../modules/marketplace.md) §2.2, each point with the place where to look |
| Decisions | Approve, send back with reasons for each point: `market.ReviewVersion` (`S2`) |
| Rules | The second reviewer works through the own list without seeing the result of the first until both are complete; differences are then shown side by side. The frame runs on an address of its own and cannot reach the portal |
| Faults | If the artifact differs from the submitted hash, then the page shows both hashes and offers no decision |

### OP-31 Offers

`/offers`, `/offers/:id` · Record · `wallet.market.offer`

| | |
|---|---|
| Reads | `market.ListAllOffers`, `market.GetOfferReport` |
| Shows | List with state, period, budget used as `CapBar`, uses; on opening: terms as the customer reads them in each language, condition as a sentence, cost by day, group without the offer beside the group with it |
| Actions | "New offer", "Change" `market.PutOffer` (`S2`); "Pause" `market.PauseOffer` (`S1`) |
| Rules | Before the signature the page shows the largest possible cost, who bears it, and how many customers would see it. Cashback and points are booked as movements of their own (`MKT-075`) |
