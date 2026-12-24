@w /home/user/wt/w7-04
# ORDER: reach: Languages and texts; Scripts and direction; Calendars, names and addresses; Window, terms and separation; Products, late payments, blocked categories, report; Measures and closing of the module (W3-07.1, W3-07.2, W3-07.3, W7-06.1, W7-06.2, W7-06.3). Side A
Worktree /home/user/wt/w7-04, branch work/w7-04, workspace folder wallet/backend.
OWNS: wallet/proto/wallet/v1/reach*.proto, wallet/backend/modules/reach, wallet/backend/fakes/reach-fake, registers and samples of this module, migrations 0320 to 0329, wallet/docs/modules/reach.md (status, "Decisions taken here"), wallet/notes/w7-04.md.
DO all, one commit each:
1. Languages and texts (RCH-001..008, RCH-083).
2. Scripts and direction (RCH-010..014).
3. Calendars, names and addresses (RCH-020..023).
4. Window, terms and separation (RCH-070..073).
5. Products, late payments, blocked categories, report (RCH-074..078).
6. Measures and closing of the module (RCH-080..082).
Server side only: what a row asks of a page of the app or portal is left out and named in the note; the row then stays `SPEC` or becomes `WIP` with the part that is built. FIRST, own commit: `SetPreferences` and `GetPreferences`, so that a customer can opt in to USSD; then `suite::run` against the real module for all that is built. Also in part 1: every language carries its words for a secret, for asking and for refusing with the text pack (`Book::words` of `messages`; a language without them stays refused), with real words for English, French, Spanish, Portuguese, Arabic, Amharic, Swahili, Hindi, Chinese and Indonesian as drafts that somebody who knows the language must confirm.
ATTACK in the tests: a preference set for another person or by an agent without the customer; a language that is not offered; a text pack with a changed text, a missing language, a sentence glued together, control characters or a false digest; a machine translation in a live release; a name in another direction that changes how an amount reads; a window joined or left without approval; money of a window product that earns interest or mixes with other money; a price raised after signing; a merchant category that is not known; counts so small that they name a person.
@note wallet/docs/module-howto.md
@note wallet/notes/w7-04.md
@api wallet/backend/modules/reach
@pack modules/reach.md --sec 2.1,2.2,2.3,2.4,3.1,3.2,4 --req RCH-001..008,RCH-083,RCH-010..014,RCH-020..023,RCH-070..073,RCH-074..078,RCH-080..082 --ops reach.GetLanguages,reach.CheckMerchantCategory,reach.GetWindowOffer,reach.SwitchWindow,reach.LeaveWindow,reach.GetBoardReport,reach.GetAccessMeasures
