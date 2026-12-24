@w /home/user/wt/w6-01
# ORDER: cards: Card data, request and delivery; Activation, freeze, loss; Replacement, renewal, states of the processor; Controls and limits; Authorisation (W6-01.1, W6-01.2, W6-01.3, W6-01.4, W6-01.5). Side A
Worktree /home/user/wt/w6-01, branch work/w6-01, workspace folder wallet/backend.
OWNS: wallet/proto/wallet/v1/cards*.proto, wallet/backend/modules/cards, wallet/backend/fakes/cards-fake, registers and samples of this module, migrations 0240 to 0249, wallet/docs/modules/cards.md (status, "Decisions taken here"), wallet/notes/w6-01.md.
DO all, one commit each:
1. Card data, request and delivery (CRD-001..018).
2. Activation, freeze, loss (CRD-020..025).
3. Replacement, renewal, states of the processor (CRD-026..029).
4. Controls and limits (CRD-030..035).
5. Authorisation (CRD-040..044).
This module has no interface yet: first commit = the declarations in wallet/proto from the module document, registers, samples, then `python3 ../scripts/orders/new-module.py cards 240`; module and fake pass the suite, `suite::run` also runs against the real module, operations of later steps answer `FeatureDisabled`. Other modules and the card processor are reached only through traits of this module; the tests have own implementations. Money moves only through the port to `movement`; this module books nothing. A complete card number, its check value or a card PIN never reaches this module, a log, an error or an event: only references and the last four digits; a value that looks like a card number is refused.
ATTACK in the tests: a card of another person by its ID; a card activated by somebody who only stole the letter; an authorisation after the freeze, at the same moment as the freeze, or for a card reported lost; the same authorisation twice, late, in the wrong order or larger afterwards; controls loosened without the approval that the document names; an authorisation from a processor without its signed statement; a limit passed by many at once; a decision that takes longer than its deadline counted as a yes; amounts in currencies with 0 and 3 decimals.
@note wallet/docs/module-howto.md
@lines wallet/docs/interfaces-howto.md 1,200
@pack modules/cards.md --sec 2.1,2.2,2.3,2.4,2.5,2.6,2.7,3.1,3.2,3.3,3.4,4.1,4.2,4 --req CRD-001..018,CRD-020..025,CRD-026..029,CRD-030..035,CRD-040..044 --ops card.List,card.Get,card.Request,card.StartPinChange,card.StartDetailsView,card.Activate,card.Freeze,card.Unfreeze,card.Cancel,card.Block,card.ReleaseActivation,card.Unblock,card.Replace,card.HandleStateChange,card.SetControls,card.SetLimits,card.ListAuthorisations,card.HandleAuthorisation,card.HandleReversal
