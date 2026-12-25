# Pages: People

Common behaviour, meaning of the rows and navigation: [operations portal](../operations-portal.md). Rules behind the pages: [operations](../../modules/operations.md) §5.2 and §5.3, [parties](../../modules/parties.md), [identity](../../modules/identity.md), [onboarding](../../modules/onboarding.md).

### OP-10 Find a customer

`/customers` · List · `wallet.ops.search`

| | |
|---|---|
| Reads | `ops.SearchCustomers`, `party.FindByValue`, `party.SearchByName` |
| Shows | One field for one exact value. Under it the forms that are accepted: phone number, identity number, wallet number, last four digits of a card with three letters of the name, movement reference, party ID |
| Columns | Masked name, year of birth, place of the branch or outlet, level, state. At most `ops.searchMaxResults` rows, without a word about further ones |
| Actions | "Open" asks for the reason (`call`, `case`, `review`, `request`, `audit`) and, for `case` and `review`, for the open item: `ops.OpenCustomer` (`S0`) → OP-11 |
| Rules | The value is never in the address, in the title or in the history of the browser. After opening, the field is empty. A caller is proven with `support.VerifyCaller` before the reason `call` shows more than the overview |
| Faults | `WLT-2503`: "A complete value is needed". `WLT-2504`: "The daily number of searches is reached. The team leader has been told". `WLT-2507`, `WLT-2508` say the rule, never whose record it is |

### OP-11 Customer

`/customers/:id`, `/customers/:id/:section` · Dossier · `wallet.ops.view` and an open customer view

| | |
|---|---|
| Reads | `ops.GetCustomerSection`, which asks the module of the section |
| Shows | `SubjectBar` with masked name, level, state, language, time zone, time left of the view, open stop or restriction; below it the section |
| Sections | Table below. A section without the right is not shown |
| Actions | Of the section, always as a prepared action with preview: `ops.PrepareAction` (`S1`), second person `ops.ApproveAction` (`S2`) or `ops.RejectAction`; "Close" `ops.CloseCustomer` |
| Rules | A protected record opens only with `wallet.ops.view.protected`. One field at a time is opened with `Reveal` and a reason (`ops.RevealValue`, `S0`). When the view ends, the page is emptied and offers "Open again with a reason". An action whose rule stands in [operations](../../modules/operations.md) §17 shows its class in words before it is started |
| Faults | A section whose module does not answer says so; the others stay usable |
| Phone | Subject bar in two lines, sections as tabs that scroll |

| Section | Content | Reads | Actions |
|---|---|---|---|
| Overview | Contact, level, open cases, balance in total, last contact, warnings that concern the work, `DayRail` of the last 24 h | `party.GetMasked`, `ops.GetCustomerSection` | "Call code" `support.CheckCallCode`, `support.AskCallConfirmation`; "Block access" `identity.BlockAccess` (`S0`); "Emergency stop" `trust.SetEmergencyStop` (`S0`) |
| Record | OP-12 | | |
| Accounts | Wallets with available and held money, linked bank accounts with age, cards, loans, savings, groups, policies; unknown codes of the core; state of the history index | `account.List`, `account.Get`, `wallet.List`, `card.List`, `lending.ListLoans`, `savings.ListGoals`, `savings.ListDeposits`, `savings.ListGroups`, `savings.ListPolicies` | "Statement or letter" `account.RequestStatement`, `account.GetStatement`; "Build the history again" `account.RebuildIndex` with `wallet.account.reindex`; opens OP-48, OP-61, OP-64, OP-67 |
| Movements | History with filter by account, kind, state and day; payees, schedules and requests; purchases with tokens; transfers abroad and recalls | `account.ListEntries`, `account.GetEntry`, `account.Search`, `account.GetReceipt`, `transfer.ListPayees`, `transfer.ListSchedules`, `payment.ListDebits`, `transfer.ListRecalls`, `payment.ListPurchases` | "Pause", "Resume", "Cancel" of a schedule: `transfer.PauseSchedule`, `transfer.ResumeSchedule`, `transfer.CancelSchedule`; token again: `payment.GetToken`, `payment.SendToken`; automatic payment: `payment.PauseAutoPay`, `payment.ResumeAutoPay`, `payment.CancelAutoPay`, `payment.SkipAutoPay`; opens OP-33 |
| Devices | Phones with age and strength, sessions, security events, PIN state without any value, recoveries, protection with trusted persons, answers to warnings | `identity.ListDevices`, `identity.ListSessions`, `identity.ListSecurityEvents`, `identity.GetRecovery`, `trust.GetProtection`, `trust.GetEmergencyStop` | "Remove phone" `identity.RemoveDevice` (`S0`); "End sessions" `identity.EndSession` (`S0`); "Start recovery" `identity.StartRecovery` (`S1`), `identity.StopRecovery`; "Restore access" `identity.UnblockAccess` (`S2`); "Lift the stop" `trust.LiftEmergencyStop` (`S2`) after a check in person |
| Limits | `LimitRows` with what is used, by whom each limit was set | `pricing.GetRemainingLimits` | "Temporary limit" `pricing.GrantTemporaryLimit` (`S2`) |
| Consents | Consents and terms with version and channel, partners with access, privacy requests | `consent.List`, `consent.ListPartnerAccess`, `consent.ListPrivacyRequests`, `market.ListAccess` | "Withdraw" `consent.Withdraw` (`S1`); "New request" `consent.StartPrivacyRequest`; "End mandate" `market.EndMandate` |
| Cases | Complaints, disputes, fraud reports, risk cases that are not restricted, conversations | `support.ListCases`, `support.ListConversations`, `trust.ListReports`, `risk.ListCases` | "New complaint" OP-75; "Report a fraud" `trust.ReportFor`; opens OP-73, OP-74, OP-86; the risk view OP-87 with `wallet.risk.view` |
| Messages | What was sent, on which channel, with which result; documents | `message.GetStatus`, `message.GetDocument` | "Send again" `message.SendAgain` (`S1`); a document opens OP-80 |
| Notes | Notes of staff with date and role | `ops.GetCustomerSection` | "Write a note" through `ops.CommentItem` of the open item |

### OP-12 Record of a person or organisation

`/customers/:id/record` · Record · `wallet.party.view` and an open customer view

| | |
|---|---|
| Reads | `party.GetMasked`, `party.ListRelations`, `party.GetHistory` with `wallet.party.history` |
| Shows | Names in each script, contacts, documents with end date, identity numbers, address, tax residence, all masked with a lock; for an organisation registration, owners with shares as a tree, persons who may act; relations, nominees; history of each field with source and evidence |
| Actions | Opening a value: `party.Get` (`S0`) with `wallet.party.reveal`; "Correct" `party.Update` (`S2` for verified data); "Change number" `party.ChangePhone` (`S2`), `party.CancelPhoneChange`; "Add document" `party.AddDocument`, `party.SetIdentityNumber`, `party.AddContact`; owners and nominees `party.SetOwnership`, `party.PutNominee`; relations `party.AddRelation`, `party.AcceptRelation`, `party.EndRelation`; "Restrict" `party.SetStatus` (`S0`), "Release" (`S2`) |
| Rules | A correction shows old and new value, the evidence, and which other records use the value. A new number is told to the old and the new one before it counts |

### OP-13 Applications

`/applications` · List · `wallet.onboarding.view`

| | |
|---|---|
| Reads | `onboarding.ListApplications` |
| Filters | State, kind (person, child, organisation, upgrade), channel, journey, reason, "waits for the customer" |
| Columns | Masked name, kind, level asked for, state with reason, channel, started, deadline |
| Actions | Opens OP-14; "Capture for a person" OP-15 with `wallet.onboarding.assist` |

### OP-14 Application

`/applications/:id` · Record · `wallet.onboarding.view`

| | |
|---|---|
| Reads | `onboarding.GetApplication`, `onboarding.OpenImage` with `wallet.onboarding.view_documents` |
| Shows | `StateTrack` of the steps; `DocumentView` with watermark; `MatchTable` of typed, read and official data; result of face and liveness as passed or not passed; screening; duplicates; earlier attempts |
| Actions | "Approve", "Refuse", "Ask again": `onboarding.DecideApplication` (`S1`, `S2`); "Link a bank customer" `onboarding.LinkCustomer` (`S2`) |
| Rules | Each picture is asked for one by one with its reason and leaves the page when the case closes. The text for "Ask again" is chosen from the catalogue, so the customer reads it in the own language. No score of a face check is shown, only the result and its reason |
| Faults | A register that does not answer is "Not available", never "Not matching" |

### OP-15 Capture an application

`/applications/new` · Steps · `wallet.onboarding.assist`

| | |
|---|---|
| Reads | `onboarding.GetApplication` |
| Steps | Who is present and how this was checked; phone number with code on the person's own phone; steps of the journey (`onboarding.StartAssisted`, `onboarding.SubmitStep`); terms, read by the person on the own phone or on paper; summary |
| Rules | The person's code and PIN are typed only on the person's phone (`OPS-106`). The page says so where the code is asked. An application can be left; `onboarding.Resume` continues it from OP-13 at the same step |
| Phone | Made for a tablet: one step per page, pictures with the camera |

### OP-16 Closures

`/closures`, `/closures/:id` · List · `wallet.onboarding.view`

| | |
|---|---|
| Reads | `onboarding.ListClosures`, `onboarding.GetClosure` |
| Columns | Masked name, who asked, reason, state, day on which it acts, what is still open |
| Shows | On opening: every obligation by module with amount and link; way to object; letters sent |
| Actions | "Close a customer" `onboarding.RequestClosure` (`S2`); "Undo" `onboarding.CancelClosure` while it waits |

### OP-17 Duplicates, number claims, deaths

`/identity-cases`, `/identity-cases/:id` · List · `wallet.party.view`

| | |
|---|---|
| Reads | `party.ListCases` |
| Filters | Kind: duplicate, number claim, death; state; deadline |
| Shows | On opening: two records side by side as `MatchTable`; for a merge what moves, which record stays, and what cannot be undone; for a number claim both holders with last use; for a death the document, the nominees and the holdings |
| Actions | "Merge" `party.Merge` (`S3`), "Not the same" `party.DecideDuplicate`; "Give the number", "Keep the number" `party.DecideNumberClaim` (`S2`); "Confirm the death" `party.ReportDeath`, `party.SetStatus` (`S2`), "This was an error" `party.CancelDeath`; "Estate" opens OP-55 after a confirmed death |
| Rules | A merge shows the balances of both sides before and after. It is not offered while one of the two has an open movement |

### OP-18 Branch

`/branch` · Steps · `wallet.ops.assist`

| | |
|---|---|
| Reads | `ops.OpenCustomer`, `ops.GetCustomerSection` |
| Steps | Presence: code from the person's app, or identity document compared by staff; what is to be done; summary on a second screen that faces the person; receipt |
| Actions | "Record the presence" `ops.ConfirmPresence` (`S1`); "Confirm the person" `identity.ConfirmPerson` (`S2`); actions of OP-11 that a branch may do; "Emergency stop" `trust.SetEmergencyStop` (`S0`) |
| Rules | Without presence every action is refused with `WLT-2519`. A video or phone call is not offered as a choice. The page has no field for a PIN or a code of the customer |
| Phone | Made for a tablet at the counter; the second screen shows only the summary |

### OP-19 Agents who confirm persons

`/confirmers` · List · `wallet.identity.confirmers`

| | |
|---|---|
| Reads | `identity.ListConfirmers` |
| Columns | Outlet, agent, since when, confirmations today and in 30 days, refused later |
| Actions | "Name", "End" `identity.SetConfirmer` (`S3`) |
