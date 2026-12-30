@w /home/user/wt/w6-05
# ORDER: frame part 22: a person asks for a code by SMS and signs in with it, through the real programs. Side A
Branch work/frame-22, workspace folder wallet/backend. No survey. ONE goal: in wallet/backend/tests/signin the real programs `wallet-watch`, `wallet-people`, `wallet-identity`, `wallet-service`, `wallet-connector`, `connector-sample` run; a person asks for a code (`identity` operation of the document), the SIM is checked, the code arrives in the outbox of the sample, the person gives it back and it counts as `number`. 110 calls; do not stop before the goal is reached or the calls are used. Commit each point. Compile one crate at a time; build into one target folder only.
OWNS: wallet/backend/tests/signin, parts/{identity,people,service,connector,connector-sample}, modules identity, messages, connectors (small additions), "Decisions taken here" of their documents, wallet/notes/frame-22.md. NOT kit/*, other parts and modules, tools/reqcheck, tools/testdata.
DO, in this order:
1. `messages` in `wallet-service`: the rule and the text for `identity.code` from a signed release file, read as `wallet-connector` reads its release (parts/connector/src/release.rs; share the reader inside `parts` only if it is short, else the same form); without the file nothing is sent. The text is the one of the release in the language of the person, never a text of the program.
2. `messages` sends through `wallet-connector` (`connector.v1` `Send`, purpose rule as its document names it) instead of a provider of its own; the code never in a log, a stored row in clear, or an error.
3. More than one connector in `wallet-connector`: `sample` for SIM and for messages (one registration with both types, if the contract allows it; else two from the same file).
4. `wallet-identity` started for real, with the settings `messages.address`, `connector.address`, `sim.connector`, `people.address`.
5. The test of the goal, then: a wrong code five times = void; the code of another person; a second use; a code after its life; SIM changed yesterday = no SMS leaves; the provider accepts and never delivers = the person can ask again after the waiting time; `wallet-service` stopped hard after it sent and before it answered, then the same request again: one SMS.
6. The search for the code and the number: after the run no table, log or file of any program (except the outbox of the sample) holds either in clear.
If a real fault of a module shows, repair it if it is under 40 lines and changes no rule; else name it first in the report.
@note wallet/notes/frame-21.md
@pack modules/identity.md --req IDN-020,IDN-022,IDN-023
@pack modules/messages.md --req MSG-020..026
@lines wallet/backend/parts/service/src/messaging.rs 1,200
@lines wallet/backend/parts/service/src/setup.rs 1,170
@lines wallet/backend/parts/identity/src/sms.rs 1,111
@lines wallet/backend/parts/identity/src/setup.rs 1,130
@api wallet/backend/modules/messages
