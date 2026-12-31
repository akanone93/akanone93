# CR-0015 End and list the sessions of a company

| | |
|---|---|
| From | W-CORE, `feat/ready-wallet-core` |
| To | W-ENGINE |
| Date | 2026-12-31 |
| State | open |
| Needed before | FWA-10, `business` |

## Need

The documents let `business` call `identity.EndSession` and `identity.ListSessions` (`BUS-008`): a person who loses a role in a company also loses the open sessions there. `By::of` in `modules/identity/src/manage.rs` refuses `business` with "Sessions of companies are not built". So a removed user keeps an open session until it ends by itself.

## Proposal

1. `By::of` accepts `business` for both operations, with a reason of its own to note.
2. It ends and lists only sessions that were opened for that company, never the private ones of the person. If the company of a session is not stored, refuse and say so here: then the data comes first.
3. Test: another company, a private session and a repeat.

`business` is connected by W-CORE as soon as this answers.
