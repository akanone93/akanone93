// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Every query of the module.

use kit_db::{Digest, RowId};

kit_db::queries! {
    module = "movement", list = ALL;
    /// Stores a quote.
    write PutQuote = "queries/put_quote.sql": (
        &'a [RowId], &'a [String], &'a [i64], &'a [String], &'a [i64], &'a [String]
    ) -> ();
    /// Stores a movement as received, or says why not.
    write ReceivePayment = "queries/receive_payment.sql": (
        RowId, RowId, RowId, &'a str, &'a str, &'a str, &'a str, &'a str, &'a str, &'a str,
        i64, &'a str, i64
    ) -> (String, RowId);
    write DecideIncoming = "queries/decide_incoming.sql": (RowId, &'a str, Option<&'a str>)
        -> (bool);
    read OriginalOf = "queries/original_of.sql": (&'a str, &'a str) -> (RowId, RowId, String, i64);
    write LinkReturn = "queries/link_return.sql": (RowId, &'a str) -> (bool);
    write LockReturn = "queries/lock_return.sql": (RowId,) -> (bool);
    /// Money received that is decided and not booked.
    read Arriving = "queries/arriving.sql": (i64, i64, i64, RowId) -> (
        RowId, i64, String, String, Digest
    );
    read Incoming = "queries/incoming.sql": (RowId) -> (Option<String>, Option<String>);
    write Receive = "queries/receive.sql": (
        RowId, &'a str, &'a str, RowId, RowId, bool, Option<RowId>, &'a str, RowId, &'a str,
        &'a str, RowId, Digest, bool, i64, i64
    ) -> (String, Option<RowId>, Option<i64>);
    /// Holds a movement until the transaction ends.
    lock(10) LockMovement = "queries/lock_movement.sql": (&'a [RowId]) -> (Option<String>);
    /// Changes the state of a movement.
    write Step = "queries/step.sql":
        (RowId, &'a str, &'a str, Option<&'a str>, i64) -> (bool);
    /// Notes that a quote needs a second person.
    write NeedSecond = "queries/need_second.sql": (RowId, &'a str, &'a str) -> ();
    /// The rule that asks a second person for a quote, and its end.
    read Need = "queries/need.sql": (RowId) -> (String, i64, Vec<String>);
    /// Notes the other holders of a joint wallet who have to approve a quote.
    write NeedHolders = "queries/need_holders.sql": (RowId, &'a [String]) -> ();
    /// Who has approved a movement besides its payer.
    read Approvers = "queries/approvers.sql": (RowId) -> (String);
    /// The confirmations on which a movement rests: party, approval and content.
    read Confirmations = "queries/confirmations.sql": (RowId) -> (String, RowId, Digest);
    /// Records the decision of the second person.
    write Decide = "queries/decide.sql": (
        RowId, RowId, &'a str, &'a str, &'a str, Option<Digest>, i64, RowId, &'a str
    ) -> (String);
    /// The movement, if everybody who has to has approved it.
    read Approved = "queries/approved.sql": (RowId) -> (RowId);
    /// The movement of a key.
    read FindKey = "queries/find_key.sql": (&'a str, RowId) -> (RowId);
    /// Movements whose time for the second person has ended.
    read Overdue = "queries/overdue.sql": (i64, i64) -> (RowId);
    /// The text of a confirmation, if its hash is the approved one.
    read Confirmed = "queries/confirmed.sql": (&'a str, Digest) -> (Option<String>);
    /// Stores a mandate as waiting, or says why not.
    write PutMandate = "queries/put_mandate.sql":
        (&'a [Option<RowId>], &'a [Option<String>], i64, Option<i32>, Digest, i64) -> (String);
    /// Makes a waiting mandate active.
    write Activate = "queries/activate_mandate.sql": (RowId) -> (bool, Option<RowId>);
    /// Ends a mandate.
    write End = "queries/end_mandate.sql": (RowId) -> (bool);
    /// Notes that the guard has ended it too.
    write Told = "queries/told_mandate.sql": (RowId) -> ();
    /// Binds a quote to a mandate and an execution.
    write Bind = "queries/bind_mandate.sql": (RowId, RowId, i32) -> ();
    /// Keeps what a program may do with a mandate; false if the mandate has another form.
    write PutProgram = "queries/put_program.sql":
        (RowId, &'a [u8], &'a str, i64, Option<i64>, &'a [RowId]) -> (bool);
    /// Keeps the order of a program for which a quote was made.
    write PutProgramOrder = "queries/put_program_order.sql": (RowId, RowId, RowId) -> ();
    /// Key, amount and shops of the program of a mandate.
    read ProgramOf = "queries/program_of.sql": (RowId) -> (Vec<u8>, Option<i64>, Vec<RowId>);
    /// Counts the execution of a movement.
    write Use = "queries/use_mandate.sql": (RowId, i64) -> (bool);
    /// Marks a mandate whose payee is an account outside.
    write PutMandatePayee = "queries/put_mandate_payee.sql": (RowId) -> (bool);
    /// Ties the debit of a network to a quote.
    write PutQuoteDebit = "queries/put_quote_debit.sql": (RowId, &'a str) -> (bool);
    /// Whether this debit of a network has paid.
    /// Whether the debit of this quote has been paid.
    read DebitPaid = "queries/debit_paid.sql": (RowId) -> (bool);
    read DebitUsed = "queries/debit_used.sql": (&'a str) -> (bool);
    /// A mandate by its ID.
    read FindMandate = "queries/mandate.sql":
        (RowId) -> (String, String, RowId, String, i64, String, String, i32, Option<String>);
    /// For which company a mandate is, who made it and whom it still needs.
    read CompanyOf = "queries/company_of.sql": (RowId) -> (
        String, Option<String>, i32, i64, Option<i64>, Option<i32>, Option<String>
    );
    write PutCompany = "queries/put_company.sql":
        (RowId, &'a str, Option<&'a str>, i32, i64) -> (bool);
    /// Keeps the approvals of a company; false if others stand there.
    write PutApprovals = "queries/put_approvals.sql": (
        Option<RowId>, Option<RowId>, &'a [RowId], &'a [String], &'a [String], Digest
    ) -> (bool);
    write DeclineMandate = "queries/decline_mandate.sql": (RowId) -> (String);
    write AgreeMandate = "queries/agree_mandate.sql": (RowId, i64) -> (String);
    /// Keeps the items of a container that lead to its root.
    write KeepContainer = "queries/keep_container.sql": (
        RowId, &'a str, i32, i64, Digest, &'a [Vec<u8>], &'a [Vec<u8>], i64
    ) -> (bool);
    /// Begins the movement of a container; false for one that has begun.
    write OrderContainer = "queries/order_container.sql": (
        &'a [RowId], &'a str, &'a str, Digest, i64, &'a [String], &'a [RowId],
        &'a [Option<String>], &'a [RowId], &'a [String], &'a [String], i64
    ) -> (bool);
    /// Holds an item that waits and says what it becomes.
    write BeginItem = "queries/begin_item.sql": (RowId, i32) -> (
        Option<bool>, Option<String>, Option<String>, Option<RowId>, Option<String>,
        Option<String>, Option<RowId>, Option<String>, Option<i64>
    );
    write BindItem = "queries/bind_item.sql": (RowId, RowId, i32) -> (Digest);
    write RefuseItem = "queries/refuse_item.sql": (RowId, i32, &'a str) -> (bool);
    write StopContainer = "queries/stop_container.sql": (RowId, &'a str, i64) -> (Option<RowId>);
    write CloseContainer = "queries/close_container.sql": (RowId, i64) -> (bool);
    /// Items that wait, the next of each open container.
    read ItemsDue = "queries/items_due.sql": (RowId, i64, i64) -> (
        RowId, i32, RowId, String, RowId
    );
    read ContainersOpen = "queries/containers_open.sql": (RowId, i64) -> (RowId);
    read ContainerOf = "queries/container.sql": (RowId) -> (
        String, RowId, Digest, String, i32, String, i64
    );
    read ContainerSums = "queries/container_sums.sql": (RowId) -> (String, i64, i64);
    read ContainerLines = "queries/container_lines.sql": (RowId, i32, i64) -> (
        i32, String, Option<RowId>, Option<String>
    );
    /// The container movement of each of these movements that is an item.
    read ItemsOf = "queries/items_of.sql": (&'a [RowId]) -> (RowId, RowId, Digest);
    /// Ended mandates that the guard has not ended yet.
    read Untold = "queries/untold.sql": (i64) -> (RowId);
    /// The mandate for which a quote was made.
    read Bound = "queries/bound.sql": (RowId) -> (RowId, i32, Digest, Digest, String);
    /// The mandates of these movements.
    read Uses = "queries/uses.sql": (&'a [RowId]) -> (RowId, RowId, i32, Digest, bool);
    /// Who asked for a quote, when it ends and its movement.
    read Asked = "queries/asked.sql": (RowId) -> (String, i64, Option<RowId>);
    /// The quote of a movement.
    read QuoteOf = "queries/quote_of.sql": (RowId) -> (RowId);
    /// Closes a quote that has ended without a movement.
    write Close = "queries/close_quote.sql": (RowId, i64) -> (bool);
    /// The hash of a content.
    read HashOf = "queries/hash.sql": (&'a str) -> (Digest);
    /// Keeps a page of the stream of ends.
    write NoteEnds = "queries/note_ends.sql": (
        Option<&'a str>, &'a str, &'a [String], &'a [String], &'a [Option<RowId>], &'a [i64]
    ) -> ();
    /// How far the stream of ends has been read.
    read Watch = "queries/watch.sql": () -> (String);
    /// Why a movement must not be authorised.
    read EndedOf = "queries/ended_of.sql": (RowId) -> (Option<String>);
    /// Notes the phone key of a quote.
    write NoteKey = "queries/note_key.sql": (RowId, &'a str) -> ();
    /// Notes the structured reference of a quote.
    write NoteReference = "queries/note_reference.sql": (RowId, &'a str) -> (bool);
    /// Whether this source has completed a payment to this destination.
    read CaseFacts = "queries/case_facts.sql": (RowId) -> (bool, bool);
    read KnownPayee = "queries/known_payee.sql": (RowId, RowId) -> (bool);
    /// A quote by its ID.
    read FindQuote = "queries/find_quote.sql": (RowId) -> (
        String, i32, String, RowId, RowId, String, String, i64, i64, i64, i64, i64, i64, String,
        i64
    );
    /// A movement by its ID: what it is.
    read Find = "queries/find.sql": (&'a [RowId]) -> (
        String, String, i32, String, Option<String>, String, String, RowId, RowId, String,
        String, i64, i64, i64, i64, i64
    );
    /// A movement by its ID: its charges, proof and times.
    read FindMore = "queries/find_more.sql": (&'a [RowId]) -> (
        Vec<String>, Vec<i64>, Vec<String>, RowId, RowId, Digest, Option<RowId>, Option<RowId>,
        i64, Option<i64>, String, RowId, Option<String>
    );
    /// The latest movement with the same source, destination and amount.
    read Recent = "queries/recent.sql": (RowId, RowId, i64, i64) -> (i64);
    /// Movements that wait to be carried out, the oldest first.
    read Open = "queries/open.sql": (i64, i64, i64, RowId) -> (RowId, i64);
    /// The changes of state of a movement, in their order.
    read Changes = "queries/changes.sql": (RowId) -> (Option<String>, String);
    /// The movement with a reference.
    read ByReference = "queries/by_reference.sql": (&'a str) -> (RowId);
    /// What waits for the decision of this person: under the rules of these payers, from these
    /// joint wallets, and these claims.
    read AskedOf = "queries/asked_of.sql": (
        &'a str, i64, &'a [String], &'a [String], &'a [RowId], &'a [RowId], i64, RowId, i64
    ) -> (RowId);
    /// The movements of a party, the newest first.
    read ListOwn = "queries/list.sql": (
        &'a str, i64, RowId, i64, Option<&'a str>, Option<&'a str>, Option<&'a str>,
        Option<i64>, Option<i64>, Option<i64>, Option<i64>, Option<RowId>, Option<RowId>,
        Option<&'a str>, Option<&'a str>
    ) -> (RowId);
    /// Notes the hold of a movement that may leave, and its deadline.
    write NoteHold = "queries/note_hold.sql": (RowId, RowId, i64, Option<i64>) -> (bool);
    /// Records the request before it leaves.
    write Send = "queries/send.sql": (&'a [RowId], &'a str, &'a str, &'a [i64]) -> (bool);
    /// Whether money and counters are as the state says; raises the alarm if not.
    write Whole = "queries/whole.sql": (RowId, i64) -> (bool);
    /// Keeps the module that owns the service of a quote.
    write PutService = "queries/put_service.sql": (RowId, &'a str, i64, i32) -> ();
    /// Keeps what a module reports of its service.
    write NoteReport = "queries/note_report.sql": (
        RowId, &'a str, RowId, bool, i64, bool
    ) -> (String);
    /// Notes that a report is booked.
    write BookReport = "queries/book_report.sql": (RowId, i32) -> (bool);
    /// The service of movements and what of them is captured.
    read Services = "queries/services.sql": (&'a [RowId]) -> (RowId, String, i64, i64);
    /// The next report of a movement that is not booked, and what was reported before it.
    read Unbooked = "queries/unbooked.sql": (RowId) -> (i32, bool, i64, bool, i64);
    /// Movements whose service has something to book or has lasted its lifetime.
    read Served = "queries/served.sql": (i64, i64, i64, RowId) -> (RowId, i64);
    /// Fixes what an exchange quote gives.
    write PutExchange = "queries/put_exchange.sql": (RowId, &'a str, i64, i64, &'a str, i64) -> ();
    /// What the exchanges of movements give.
    read Exchanges = "queries/exchanges.sql": (&'a [RowId]) -> (RowId, String, i64, i64, String);
    /// Keeps what the merchant port said of a quote.
    write PutReversal = "queries/put_reversal.sql": (
        RowId, &'a str, RowId, &'a str, RowId, &'a str, &'a str, &'a str, i64,
        i64,
        i64,
    ) -> (bool);
    /// The journal that a reversal of this movement mirrors.
    read Reversible = "queries/reversible.sql": (RowId) -> (Option<RowId>);
    /// What has gone back of a movement, what its receiver has, and the fee rule.
    read ReversalState = "queries/reversal_state.sql": (RowId) -> (i64, i64, String);
    /// What the fee rule of a quote gives back.
    write PutGiveBack = "queries/put_give_back.sql": (RowId, &'a str) -> ();
    /// The original of a linked movement and the relation to it.
    read LinkedOf = "queries/linked_of.sql": (RowId) -> (RowId, String, Option<i64>);
    /// The reason of a reversal and what it claims of the receiver.
    read ReasonOf = "queries/reason_of.sql": (RowId) -> (String, i64);
    /// The claim on a receiver who no longer has the money; none if one stands already.
    write PutReversalClaim = "queries/put_reversal_claim.sql": (RowId, RowId, i64) -> ();
    /// Originals and first staff of reversals.
    read ReversalOf = "queries/reversal_of.sql": (&'a [RowId]) -> (RowId, RowId, String);
    /// Whether a wallet is a merchant wallet.
    read MerchantWallet = "queries/merchant_wallet.sql": (RowId) -> (bool);
    /// The unsettled money of a merchant.
    read UnsettledOf = "queries/unsettled_of.sql": (&'a str, &'a str) -> (i64);
    write PutShop = "queries/put_shop.sql": (RowId, RowId, &'a str, Option<RowId>, Option<i64>, &'a [i64]) -> ();
    /// The merchants of movements.
    read Shops = "queries/shops.sql": (&'a [RowId]) -> (RowId, RowId, String);
    /// What can still be refunded of a payment.
    /// The fee and the tax of a payment that have not gone back.
    read ChargesLeft = "queries/charges_left.sql": (RowId) -> (i64, i64);
    /// The fee and the tax that the refund of a quote gives back.
    read RefundBack = "queries/refund_back.sql": (RowId) -> (i64, i64, i64, Vec<String>, Vec<i64>);
    read RefundRoom = "queries/refund_room.sql": (RowId) -> (i64);
    /// The payment that the refund of a quote gives back.
    read Refunded = "queries/refunded.sql": (RowId) -> (RowId);
    /// Keeps the terms of the claim of a quote.
    write PutClaim = "queries/put_claim.sql": (RowId, i64, bool) -> ();
    /// What a helper has paid in a month.
    read HelpedSum = "queries/helped_sum.sql": (RowId, &'a str) -> (String);
    /// Notes the relation under which a quote was made.
    write PutQuoteHelper = "queries/put_quote_helper.sql": (RowId, RowId, &'a str) -> ();
    /// Counts a movement in the month of its relation; false if it does not fit.
    write TakeHelp = "queries/take_help.sql":
        (RowId, RowId, &'a str, &'a str, &'a str, i64) -> (bool);
    /// Who has paid these movements for somebody else.
    read HelpersOf = "queries/helpers_of.sql": (&'a [RowId]) -> (RowId, String);
    /// The outlets of agents at which movements were started, and who stood there.
    read CountersOf = "queries/counters_of.sql": (&'a [RowId]) -> (
        RowId, bool, String, String, String, String, String
    );
    /// Notes an outlet of a quote and who stood there.
    write PutCounter = "queries/put_counter.sql": (
        RowId, bool, &'a str, &'a str, &'a str, &'a str, &'a str
    ) -> ();
    /// Who stood at the outlet of a quote, and the agents whose floats it moves.
    read CounterOf = "queries/counter_of.sql": (RowId) -> (bool, String, String);
    /// Opens the time of a claim; answers its end.
    write OpenClaim = "queries/open_claim.sql": (RowId, i64) -> (Option<i64>);
    /// Records who claims.
    write AcceptClaim = "queries/accept_claim.sql": (
        RowId, &'a str, RowId, RowId, Digest, i64, RowId, &'a str, RowId
    ) -> (String);
    /// The claims of movements.
    read ClaimsOf = "queries/claims.sql": (&'a [RowId]) -> (RowId, i64, bool, Option<String>);
    /// Marks the sender's limits of a claim as confirmed.
    write SettledClaim = "queries/settled_claim.sql": (RowId) -> ();
    /// Claims whose sender's limits are still only reserved.
    read ClaimsUnsettled = "queries/claims_unsettled.sql": (RowId, i64) -> (RowId);
    /// Claims that nobody has taken in time.
    read ClaimsDue = "queries/claims_due.sql": (i64, i64, i64, RowId) -> (RowId, i64);
    /// Puts a movement into the staff queue.
    write RaiseAlert = "queries/raise_alert.sql": (RowId, &'a str, i64) -> ();
    /// Judges an answer of the external system.
    write Judge = "queries/answer.sql": (
        RowId, &'a str, &'a str, &'a str, RowId, i64, &'a str, Option<&'a str>, Digest, i64
    ) -> (String);
    /// Sets the time of the next enquiry.
    write Enquired = "queries/enquired.sql": (RowId, i64) -> ();
    /// Keeps the decision of two persons of the staff.
    write Settle = "queries/resolve.sql": (
        RowId, bool, Digest, Option<&'a str>, &'a [String], &'a str, i64, i64
    ) -> (bool);
    /// Fixes the discount of a quote.
    write PutDiscount = "queries/put_discount.sql": (RowId, i64) -> ();
    /// The discount of a quote.
    read Discount = "queries/discount.sql": (RowId) -> (i64);
    /// Contradictions for which no exception is open yet.
    read Unexcepted = "queries/unexcepted.sql": (RowId, i64) -> (
        RowId, String, bool, Digest, String, i64, i64
    );
    /// Whether the customer is told now that it waits; true once.
    write TellPending = "queries/tell_pending.sql": (RowId, i64, i64) -> (bool);
    /// Notes that the exception is open.
    write Excepted = "queries/excepted.sql": (RowId) -> ();
    /// Movements that are neither final nor in a staff queue, the oldest first.
    read Unaccounted = "queries/unaccounted.sql": (i64, i64, RowId, i64) -> (RowId, i64);
    /// Movements of a party that are not final.
    read Obligations = "queries/obligations.sql": (i64, String, i64, RowId) -> (RowId, i64);
    /// What a person owes, by owner and currency.
    read DebtsOf = "queries/debts_of.sql": (i64, &'a str, &'a str, &'a str) -> (String, String, i64);
    /// Movements whose outcome has stayed unknown too long, the oldest first.
    read UnknownQueue = "queries/unknown_queue.sql": (i64, i64, RowId) -> (RowId, i64, i64);
    /// Movements that may leave or have left, the oldest first.
    read Leaving = "queries/leaving.sql": (i64, i64, RowId) -> (RowId, i64);
    /// Where a movement of an outbound type stands on its way.
    read Travel = "queries/travel.sql": (&'a [RowId]) -> (
        RowId, String, i64, Option<String>, Option<RowId>, Option<i64>, Option<i64>,
        Option<i64>, Option<i32>, Option<bool>, Option<String>, Option<String>, Option<i64>
    );
    /// Stores the quote of a movement on a rule or a statement.
    write PutOwedQuote = "queries/put_owed_quote.sql": (
        RowId, &'a str, &'a str, &'a str, RowId, RowId, &'a str, Option<&'a str>,
        Option<&'a str>, &'a str, Option<RowId>, Option<RowId>, &'a str, i64, i64, i64
    ) -> (bool);
    /// Stores the movement of such a quote with its basis, or says why not.
    write PutOwed = "queries/put_owed.sql": (
        RowId, &'a str, RowId, &'a str, RowId, &'a str, Option<&'a str>, Option<i32>,
        Option<&'a str>, Option<&'a str>, Option<&'a str>, &'a str, i64, i64, i64
    ) -> (String);
    /// Fails unless the booking is what is owed.
    write CheckOwed = "queries/check_owed.sql": (RowId) -> (bool);
    /// Such a quote of this module.
    read OwedOf = "queries/owed_of.sql": (RowId, &'a str) -> (
        String, Option<String>, Option<String>, String, Option<RowId>, RowId, RowId, String, i64,
        Digest
    );
    /// The accounts that pay, in their order.
    read OwedPayers = "queries/owed_payers.sql": (&'a str, &'a str, RowId, Option<&'a str>)
        -> (String, i64);
    /// What an owner owes.
    read DebtOf = "queries/debt_of.sql": (&'a str, &'a str) -> (i64);
    /// The owner of a wallet.
    read OwnerOf = "queries/owner_of.sql": (RowId) -> (Option<String>);
    /// On what these movements rest.
    read OwedShown = "queries/owed_shown.sql": (&'a [RowId]) -> (
        RowId, Option<String>, Option<String>, Option<RowId>, Option<RowId>, String, Digest, i64
    );
}
