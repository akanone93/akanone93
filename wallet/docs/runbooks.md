# Runbooks

One row for each alert that a program of the cell raises for staff (`QLT-043`). An alert without a row, and a row without an alert, fail the check of the repository. "Effect" says what customers notice if nobody acts. "First step" is where the work begins; what follows stands in the document named last. The alerts of the watch stand in [watch](modules/watch.md) §15, the signals of security in [security](security.md) §5 with their playbooks in §8.2, the jobs with their effects in `wallet/registers/parts/jobs.tsv`.

An alert that needs no action is removed, not muted.

## Programs

| Alert | Effect on customers | First step | More |
|---|---|---|---|
| `config.stale` | None at first: the program goes on with the last released values, but a new price, limit or law does not reach it | Look whether the program of `configuration` runs and answers this one; restart it, never this program, while it still serves | [configuration](modules/configuration.md) |
| `config.unusable` | None: the program keeps the values that it had, and the newest release has no effect in it | Read the key in the alert, correct its value in `configuration` and release again, or take the release back | [configuration](modules/configuration.md) |
| `migration.exportOverdue` | An institution that leaves waits for its data longer than promised | Open the export in the portal, look for the step without an end and repeat it | [migration](modules/migration.md) |
| `migration.openingNotCleared` | None: every customer has the whole balance, but the safeguarded money of the old system has not arrived in full | Compare account 1200 with the confirmation of the bank and ask the bank for the rest | [migration](modules/migration.md) |
| `migration.stopLimit` | Customers of this wave meet more faults, complaints or waiting than allowed; invitations have stopped by themselves | Look at the figure that passed its limit; go on only when its cause is gone and a named role decides it | [migration](modules/migration.md) |
| `server.certificateNotRenewed` | None yet: the program goes on until the last third of the life of its certificate is over, at most 20 minutes; after that nobody can call it and it can call nobody | Look whether the agent of the installation that exchanges certificates runs on this machine and reaches the authority; a program that was told here takes the new file by itself | [security](security.md) §3.2 |
| `server.clockDifference` | The program reports that it is not ready and gets no more work; the others take it over | Replace the machine: setting its clock right makes the program no more believable, only a new start does. Compare its sources of time before it comes back | [security](security.md) §10.4 |
| `events.noReceiver` | Another module learns nothing: warnings, ratings and pages stay old | Set the address of the named receiver in `events.receivers` of this program and start it again | [events](contracts/events.md) |
| `events.notDelivered` | The same for one event | Repeat the event with `ops.RepeatJob` once the receiver runs; look for the reason in the log of the receiver | [events](contracts/events.md) |
| `jobs.failed` | Stands in the register of the jobs, by job | Read the reason in the log by the trace; the job goes on by itself, so repeat nothing before the cause is known | [architecture](architecture.md) §7 |
| `jobs.late` | Stands in the register of the jobs, by job | Look whether a stop order or the database holds the program; restart only the program named | [architecture](architecture.md) §7 |

## Money

| Alert | Effect on customers | First step | More |
|---|---|---|---|
| `ledger.ProofFailed` | A balance can be wrong | Stop nothing by hand: the level is `tightened` already. Open the differences of the proof and compare with the watch | [ledger](modules/ledger.md) |
| `ledger.DayNotClosed` | Statements and payouts of the day wait | Read which step is open in `ledger.ListDays`; repeat the closing after its cause is gone | [ledger](modules/ledger.md) |
| `ledger.SealLate` | None at once; new evidence is missing | Look whether the key service answers | [ledger](modules/ledger.md) |
| `ledger.RootLate` | None at once; the watch cannot give cover for long | Look at the connection to the watch | [watch](modules/watch.md) |
| `ledger.Fault` | Nothing yet; the step is tried again | Read the step in the log; act if it comes again within 15 min | [ledger](modules/ledger.md) |
| `movement.ended` | A person sees a payment as ended while money may have moved outside | Compare with the external system before anything is given back | [movement](modules/movement.md) |
| `movement.mismatch` | The amount of a payment differs from what the external system says | Decide in the queue `unknown_movements`; never book by hand | [movement](modules/movement.md) |
| `wallets.hold_not_proven` | A payment waits: the bank did not prove the hold | Ask the bank for the state of the hold with its reference | [wallets](modules/wallets.md) |
| `wallets.capture_refused` | A payment waits although the money is held | Compare with the bank; the hold ends only with its proof | [wallets](modules/wallets.md) |
| `wallets.posting_refused` | A booking at the bank is missing | Give the reason of the bank to finance; the posting is repeated with the same key | [wallets](modules/wallets.md) |
| `payments.movement_does_not_fit` | A bill shows as open although money moved, or the reverse | Compare the payment with the movement it names; complete or return, never both | [payments](modules/payments.md) |
| `payments.movement_event_does_not_fit` | The same, found from an event | As `payments.movement_does_not_fit`; if the event names no movement of the module, tell security | [payments](modules/payments.md) |
| `savings.depositNotPaid` | A saver paid in and does not see the deposit | Read the state of the movement; the deposit opens by itself once it is final | [savings](modules/savings.md) |
| `lending.madeNotPaid` | A borrower accepted a loan and has no money | Read the state of the payout; it is repeated with the same key | [lending](modules/lending.md) |
| `lending.repaymentRefused` | A repayment was taken back and the loan stays due | Tell the borrower through `support`; look at the reason of the refusal | [lending](modules/lending.md) |
| `lending.postingFailed` | Interest or a fee of the day is missing | Repeat after the ledger answers; the business date stays | [lending](modules/lending.md) |
| `lending.lenderTermsDiffer` | No new loans of this lender | Compare the terms with the contract; release them with four eyes | [lending](modules/lending.md) |
| `lending.cancellationMismatch` | A borrower who withdrew still sees the loan | Compare what was given back with what was paid out | [lending](modules/lending.md) |
| `lending.productNotAllowed` | A loan product is not offered; running loans go on | Compare the product of the release with what the country allows (`loans.yearlyCostMax`, `loans.coolingOffDays`); release a corrected version | [lending](modules/lending.md) |
| `risk.eventsBehind` | Payments that look new or unusual wait for a person or are refused more often, because every signal counts as unknown | Look whether the events of `movement` and the others arrive (`events.notDelivered` of their programs); repeat what is missing and change no rule | [risk](modules/risk.md) |
| `risk.rescreenLate` | A person who stands on a new list of sanctions may not be found yet; payments are still compared one by one | Look at the screening connector and at the rate of the key service of `people`; the run goes on by itself and misses nobody | [risk](modules/risk.md) |
| `risk.signalsDiffer` | Decisions may rest on wrong counts | Compare the signals named in the log with the events of these parties; if the store of `risk` was changed by hand, call security | [risk](modules/risk.md) |
| `risk.decisionsDiffer` | Decisions may have been forged | Call security at once: a decision does not follow from its stored facts | [risk](modules/risk.md) |
| `risk.surge` | Far more payments than usual are stopped | Open the rules with the most hits in `risk`; return to the release before only with two persons | [risk](modules/risk.md) |
| `risk.fraudReportDue` | None for customers; the report to the authority is due | Open the confirmed cases with a deadline and send the report through `reporting` | [risk](modules/risk.md) |
| `risk.fraudRegisterLate` | None for customers; the register of reported accounts has not heard of a confirmed account, or of a report taken back, in time | Look at the connector of the register; until it answers, report by the way that the register keeps for outages, and note it in the case | [risk](modules/risk.md) |
| `risk.reportTakenBack` | A person was wrongly reported to the register; the report is withdrawn | Open the ended block in `risk`; tell the person, or the institution that keeps the account, and note it in the case | [risk](modules/risk.md) |
| `merchants.card_amount_differs` | A shop is paid another amount than the card was charged | Stop the payout of this sale; compare with the processor | [merchants](modules/merchants.md) |
| `merchants.merchant_work_waits` | Notices or payouts of a shop wait | Look which part does not answer | [merchants](modules/merchants.md) |

## Cards

| Alert | Effect on customers | First step | More |
|---|---|---|---|
| `card.bookingAnswer` | A purchase stays reserved | Read the answer of the engine by its key; the booking is repeated | [cards](modules/cards.md) |
| `card.cashUnclear` | A machine was allowed to give cash and nobody says whether it did | Ask the processor for the outcome; the money stays reserved until then | [cards](modules/cards.md) |
| `card.cashContradiction` | The processor or the engine says something else about cash than before, or more than was reserved | Compare the journal of the machine with the movement; correct with a movement of its own | [cards](modules/cards.md) |
| `card.cashUnordered` | A machine reports cash without a yes | Ask the processor whose order it was; nothing was taken for it | [cards](modules/cards.md) |
| `card.reversalAfterBooking` | A purchase was booked and the shop took it back | Open a case; the money goes back as a movement of its own | [cards](modules/cards.md) |
| `card.authorisationChanged` | A purchase can count twice or not at all | Ask the processor which message is right | [cards](modules/cards.md) |
| `card.clearingChanged` | The same, in the file of the day | Compare both files with the processor | [cards](modules/cards.md) |
| `card.clearingUnexpected` | A purchase without a request is charged | Decide in the queue; look whether the card was stopped | [cards](modules/cards.md) |
| `card.clearingUnmatched` | A reserved amount is not released | Match by reference with the processor | [cards](modules/cards.md) |
| `card.clearingUnreadable` | Purchases of one line are missing | Ask the processor for the line again | [cards](modules/cards.md) |
| `card.standInAboveLimit` | The processor approved more than agreed | Correct the limits at the processor today | [cards](modules/cards.md) |
| `card.standInOnStoppedCard` | A stopped card was accepted | Stop the card at the processor by telephone, then compare all stopped cards | [cards](modules/cards.md) |
| `card.standInUnreadable` | Purchases during an outage are missing | Ask the processor for the message again | [cards](modules/cards.md) |
| `card.tokenElsewhere` | A card may be in the phone of somebody else | Stop the token, call the holder | [cards](modules/cards.md) |
| `card.processorState` | A card is open here and stopped there, or the reverse | The stricter state holds; correct the other side | [cards](modules/cards.md) |
| `card.processorData` | A new card is not made | Look which field the processor refused | [cards](modules/cards.md) |
| `card.approvalRefused` | An online purchase fails | Look whether many cards are concerned; then ask the processor | [cards](modules/cards.md) |
| `card.approvalChanged` | The holder confirmed something else | Treat as fraud until the processor has explained it | [cards](modules/cards.md) |
| `card.evidenceByHand` | A dispute is filed without the documents of the holder | Hand the documents in at the processor before the deadline of the scheme | [cards](modules/cards.md) |
| `card.disputeRefused` | A holder waits for money back | Read the reason of the scheme; answer before its deadline | [cards](modules/cards.md) |
| `card.disputeResultChanged` | Money given back is asked for again | Decide in the queue `disputes` | [cards](modules/cards.md) |

## Bills and shops outside

| Alert | Effect on customers | First step | More |
|---|---|---|---|
| `payments.biller_token_refused` | A paid token does not work | Ask the biller for a new one with the reference | [payments](modules/payments.md) |
| `payments.biller_two_tokens` | One payment has two tokens, one of them is somebody else's | Ask the biller which one is right before either is shown | [payments](modules/payments.md) |
| `payments.biller_payment_does_not_fit` | The biller booked another amount | Compare with the biller; correct there, not here | [payments](modules/payments.md) |
| `payments.catalogue_import_removes_too_many` | Billers would vanish from the list; the old list stays | Ask the source whether the file is complete, then import again | [payments](modules/payments.md) |
| `payments.merchant_answer_refused` | A purchase in a shop fails | Look whether one shop or all are concerned | [payments](modules/payments.md) |

## External systems

| Alert | Effect on customers | First step | More |
|---|---|---|---|
| `connectors.Address` | Calls to one external system fail | Compare the address with the signed target; change it only with two signatures | [connectors](modules/connectors.md) |
| `connectors.ContentChanged` | One call is refused | Find the owner that built other content under one key | [connectors](modules/connectors.md) |
| `connectors.Contradiction` | A payment is final here and different outside | Compare by telephone with the external system; the state here stays | [connectors](modules/connectors.md) |
| `connectors.CredentialRefused` | Everything through this external system fails | Look whether the credential has ended; enter the new one at the gate | [connectors](modules/connectors.md) |
| `connectors.CredentialUnsigned` | None; the change was refused | Ask who tried it; playbook malicious insider | [security](security.md) §8.2 |
| `connectors.FileName` | A file of the day is missing | Ask the external system for the file with a valid name; tell security | [connectors](modules/connectors.md) |
| `connectors.ManifestDiffers` | The connector is closed | Playbook intruder in a part | [security](security.md) §8.2 |
| `connectors.MessageChanged` | A payment that came in waits | Ask the external system which message is right | [connectors](modules/connectors.md) |
| `connectors.NotHandedOver` | A result from outside is not seen by the customer | Look at the list of failed hand-overs; repair the module that owns the call, then repeat | [connectors](modules/connectors.md) |
| `connectors.PermitRefused` | One payment is not sent | Compare instruction and permit; a second one within the hour is an incident | [security](security.md) §8.2 |
| `connectors.SenderNotProven` | None; the message was refused | Ask the external system whether its certificate changed | [connectors](modules/connectors.md) |
| `connectors.StatementVoid` | A payment that came in waits | Replace the connector program; the original message lies at the watch | [connectors](modules/connectors.md) |
| `connectors.StopNotTold` | A stopped connector may still send | Stop the gate by hand | [connectors](modules/connectors.md) |

## Persons and their data

| Alert | Effect on customers | First step | More |
|---|---|---|---|
| `consent.new_request` | A person waits for an answer about own data | Take the item from the queue `privacy_requests` | [consent](modules/consent.md) |
| `consent.request_due` | The legal period of such a request ends | Decide today | [consent](modules/consent.md) |
| `consent.part_missing` | A copy of own data is incomplete | Ask the module named for its part | [consent](modules/consent.md) |
| `consent.part_failed` | The same | Read the reason of the module; ask it again | [consent](modules/consent.md) |
| `consent.erasure_failed` | Data that should be gone is there | Read which category is left; run the deletion again | [consent](modules/consent.md) |
| `consent.receiver_silent` | A partner may still use data after the consent ended | Call the partner; end its access if it does not confirm | [consent](modules/consent.md) |
| `consent.use_after_end` | Data was used after the consent ended | Stop the use at its source, then record an incident | [consent](modules/consent.md) |
| `consent.retention_failed` | Old data stays longer than allowed | Read the category; run it again | [consent](modules/consent.md) |
| `consent.retention_incomplete` | The same for a part | As `consent.retention_failed` | [consent](modules/consent.md) |
| `consent.incident_half` | None yet; a notice about an incident is owed at the end of its period | The leader sends the notice and records it with `consent.UpdateIncident` | [security](security.md) §8.3 |
| `consent.incident_due` | An authority, a bank or the persons concerned know nothing of an incident | As `consent.incident_half`, now | [security](security.md) §8.3 |
| `parties.field_not_permitted` | None; the read was refused | Look which program asked; playbook intruder in a part | [security](security.md) §8.2 |
| `parties.reveal_limit` | None; further full values are refused | Ask the person for the reason of the reads | [parties](modules/parties.md) |
| `onboarding.reviewOverdue` | A person waits longer for an account than was promised | Decide the oldest application of the queue; tell the person | [onboarding](modules/onboarding.md) |
| `onboarding.codeNotSent` | A person cannot confirm the phone number and the registration stops | Look whether `messages` answers and the gate for SMS sends; the person asks for a new code | [onboarding](modules/onboarding.md) |
| `onboarding.closureHeld` | An account that the person wants closed stays open | Open the case: a balance, a loan or an order stands in the way; settle it with the person | [onboarding](modules/onboarding.md) |
| `onboarding.closureSilent` | The closing of an account waits for a module | Look whether the module that the case names answers; the closing goes on by itself | [onboarding](modules/onboarding.md) |
| `files.residencyRefused` | Pictures of documents and parts of reports are not stored; applications and reports do not go on | Compare `files.place` of the program with the rows of the residency table for `sensitive` and `store`; never change the place to one where the store does not lie | [security](security.md) §6.4 |
| `files.unreadable` | The named picture or part of a report cannot be read | Look in the store for changes that no program made; see that the file of sealing keys still holds every old key | [W-0039](adr/w-0039-encrypted-file-store.md) |

## Reports

| Alert | Effect on customers | First step | More |
|---|---|---|---|
| `reporting.DataDiffers` | Reports of this kind are held back | Compare the read model with its owner and build it again | [reporting](modules/reporting.md) |
| `reporting.EventConflict` | The same | Find the module that sent two contents under one version | [reporting](modules/reporting.md) |
| `reporting.LedgerDiffers` | A financial report is not released | Finance compares the lines with the ledger | [reporting](modules/reporting.md) |
| `reporting.CalendarOpen` | None; a duty of the country pack has no report | Give a report of the release a `due` that covers the entry | [reporting](modules/reporting.md) |
| `reporting.DueSoon` | None yet | Finish the return | [reporting](modules/reporting.md) |
| `reporting.Overdue` | None; the institution breaks a duty | Send the return, tell the authority why it is late | [reporting](modules/reporting.md) |
| `reporting.NoReceipt` | None; the authority may not have the return | Ask the authority, send again with the same reference | [reporting](modules/reporting.md) |
| `reporting.GroupNoReceipt` | None | Open the reports of the own group; speak to nobody outside it | [reporting](modules/reporting.md) |
| `reporting.GlRefused` | None; the general ledger lacks a day | Add the missing mapping with four eyes | [reporting](modules/reporting.md) |
| `reporting.GlNoReceipt` | None; as before | Ask the owner of the general ledger, send the day again | [reporting](modules/reporting.md) |
| `reporting.WarehouseNoReceipt` | None; figures of the day are missing | Send the file again | [reporting](modules/reporting.md) |
| `reporting.ReceiverRemoved` | None | Name another receiver or end the schedule | [reporting](modules/reporting.md) |
| `reporting.ReportFor` | None | Fetch the report before it expires | [reporting](modules/reporting.md) |

## Work of staff

| Alert | Effect on customers | First step | More |
|---|---|---|---|
| `ops.actionUnanswered` | An action for a customer may or may not be done | Read the state at the owner before it is repeated | [operations](modules/operations.md) |
| `ops.auditUndelivered` | None; evidence is only in the cell | Look at the connection to the watch | [operations](modules/operations.md) |
| `ops.checklistUnsigned` | None at once | The head of the role signs or says why not | [operations](modules/operations.md) |
| `ops.revealLimit` | None | The head of the unit asks for the reason | [security](security.md) §5 |
| `support.ComplaintsUnclaimed` | A complaint has no one who works on it | Give it to a person | [support](modules/support.md) |
| `support.ComplaintsLate` | An answer is nearly late | The lead answers or asks for help today | [support](modules/support.md) |
| `support.ComplaintsOverdue` | The promised time has passed | Answer now, with the way to the outside body | [support](modules/support.md) |
| `support.CallbacksMissed` | Somebody waited for a call | Call now | [support](modules/support.md) |
| `support.CreditAboveLimit` | A person waits for money above the limit | Decide in the queue `disputes` | [support](modules/support.md) |
| `support.CreditLate` | Money after a fraud is late | Credit now; the period is a legal one | [support](modules/support.md) |
| `support.ProvisionalLate` | A provisional credit is late | Credit now | [support](modules/support.md) |
| `support.DeceptionLate` | A deceived customer waits past the time of the law | Decide or book the refund now | [support](modules/support.md) |
| `support.DeceptionPeriodMissing` | No time of the law is watched for a case of deception | Set `tricked.decideDays` and `tricked.refundHours`; handle the case now | [support](modules/support.md) |
| `support.DeskDelayed` | Messages do not reach the external desk | Look at its connector; answer from the portal meanwhile | [support](modules/support.md) |
| `support.HandlerExcluded` | None; the claim was refused | Give the case to another unit; talk to the person | [support](modules/support.md) |
| `support.NoticesOverdue` | Customers read an end that has passed | Change or end the notice | [support](modules/support.md) |
| `support.ScanOverdue` | Files of a case cannot be opened | Look whether the scan runs | [support](modules/support.md) |
| `support.WrongCallCodes` | Somebody may pretend to be staff, or staff guesses codes | Speak to the member of staff the same day | [support](modules/support.md) |

## Messages and mini apps

| Alert | Effect on customers | First step | More |
|---|---|---|---|
| `messages.audience_unknown` | A message to many was not sent | Correct the audience and release it again | [messages](modules/messages.md) |
| `messages.bulk_failures` | Many did not get a message; the campaign rests | Look at the reason of the provider; go on only then | [messages](modules/messages.md) |
| `messages.document_unavailable` | A message goes without its document | Look whether the documents can be made | [messages](modules/messages.md) |
| `messages.domain_not_authenticated` | E-mails are refused or land in spam | Put the records of the domain right | [messages](modules/messages.md) |
| `messages.sms_budget` | SMS that can wait are held | Decide whether the budget is raised; codes and warnings go on | [messages](modules/messages.md) |
| `messages.translation_missing` | Some read a message in another language | Add the text and release it | [messages](modules/messages.md) |
| `marketplace.benefit_to_take_back` | A person has points for a purchase that was given back | Decide in the case; the balance never goes below zero | [marketplace](modules/marketplace.md) |
| `marketplace.deletion_overdue` | A partner keeps data it should have deleted | Call the partner; end the contract if it does not confirm | [marketplace](modules/marketplace.md) |
| `marketplace.ending_partner_open_money` | Refunds of a partner that leaves are open | Settle before the end date | [marketplace](modules/marketplace.md) |
| `marketplace.offers_cut` | An offer is smaller than shown | Correct the budget or end the offer | [marketplace](modules/marketplace.md) |
| `marketplace.partner_suspended` | Mini apps of the partner are closed | Tell the partner what is missing | [marketplace](modules/marketplace.md) |
| `marketplace.review_overdue` | None at once; a partner works without a fresh check | Do the check or suspend | [marketplace](modules/marketplace.md) |
| `lending.disputeLate` | A wrong entry at the credit bureau stands | Answer the bureau today | [lending](modules/lending.md) |
| `lending.recordRejected` | The bureau does not know a loan or its end | Correct the record and send it again | [lending](modules/lending.md) |
| `account.unknownReason` | A bank account cannot be linked, without a clear text | Add the reason of the bank to the list of the connector | [accounts](modules/accounts.md) |
