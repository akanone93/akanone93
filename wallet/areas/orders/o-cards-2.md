@w /home/user/wt/w6-01
# ORDER: cards: Clearing, debts, stand-in; Online payments, phone wallets, recurring payments; Disputes, top-up, closing (W6-01.6, W6-01.7, W6-01.8). Side A
Worktree /home/user/wt/w6-01, branch work/w6-01, workspace folder wallet/backend.
OWNS: wallet/proto/wallet/v1/cards*.proto, wallet/backend/modules/cards, wallet/backend/fakes/cards-fake, registers and samples of this module, migrations 0240 to 0249, wallet/docs/modules/cards.md (status, "Decisions taken here"), wallet/notes/w6-01.md.
DO all, one commit each:
1. Clearing, debts, stand-in (CRD-045..050).
2. Online payments, phone wallets, recurring payments (CRD-060..067).
3. Disputes, top-up, closing (CRD-070..077).
HALF-FINISHED: request, activation, controls, replacement and authorisation are built; read the note first. FIRST, own commit: day and month of a card limit follow the calendar and time zone of the institution, given by the caller of the module or its configuration port, never by the request; the race of a late answer and a repeat (CRD-042) proven with both orders; a hold that ends by clearing or by time (CRD-017).
Money moves only through the port to `movement`. An online payment is confirmed over its exact shop, amount and currency; a token of a phone wallet is bound to one device and one card.
ATTACK in the tests: a clearing without an authorisation, larger than it, twice, in another currency or after the reversal; a debt that takes money which belongs to a joint owner or a hold; stand-in answers above their limit or after the freeze; an online payment confirmed for one shop and used for another; a token that goes on after loss, closing or a change of the phone; a recurring payment after it was ended; a dispute refunded twice or by the person who opened it; a top-up from a card of somebody else, or taken back after the money was spent; a card closed with open amounts.
@note wallet/docs/module-howto.md
@note wallet/notes/w6-01.md
@api wallet/backend/modules/cards
@pack modules/cards.md --sec 2.1,2.2,2.3,2.4,2.5,2.6,2.7,3.1,3.2,3.3,3.4,4.1,4.2,4 --req CRD-045..050,CRD-060..067,CRD-070..077 --ops card.HandleClearing,card.StartWalletProvisioning,card.ListTokens,card.RemoveToken,card.ListRecurring,card.BlockMerchant,card.AnswerOnlineApproval,card.HandleOnlineApprovalRequest,card.HandleTokenChange,card.RaiseDispute,card.AddDisputeEvidence,card.WithdrawDispute,card.PrepareTopUp,card.HandleDisputeChange
