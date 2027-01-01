# Events

## 1. Envelope

Events follow CloudEvents 1.0 in JSON, with Protocol Buffers as the schema of `data`.

| Field | Content |
|---|---|
| `id` | `evt_…`, unique; used to detect repeats |
| `type` | Name and major version: `movement.completed.v1` |
| `source` | `<cell>/<module>` |
| `subject` | ID of the aggregate the event is about |
| `time` | When the change was committed |
| `sequence` | Position within the aggregate, starting at 1, without gaps |
| `cause` | `cau_…` of the transaction that wrote the event ([proofs](proofs.md) §11) |
| `traceparent` | W3C trace context |
| `data` | IDs, codes, amounts and states. Never names, phone numbers, identity numbers or free text |

## 2. Delivery

```mermaid
flowchart LR
  M[Module change] -->|same transaction| O[(outbox of the module)]
  O --> D[Dispatcher in the part of the module]
  D --> I[Modules that the module map allows]
  D --> A[App stream in api]
  D --> H[connector and its gate: signed webhooks to partners and bank systems]
```

- Each part delivers the events of its own modules. The receiver checks the certificate of the sender and that this sender may publish this type.
- An event is news, never an order: a receiver that would move money or give a right because of an event reads the fact from its owner first.
- An event is the fast way to learn a result, not the only one. A module that waits for a result asks for it if no event arrives (`ARC-099`).
- Delivery is at least once. Order is kept for each `subject`; there is no order between subjects.
- A subscriber that fails is retried with growing delays. After `events.maxAttempts` the event moves to the list of failed deliveries, an alert is raised, and later events of the same subject wait.
- Outside receivers get webhooks signed according to the Standard Webhooks convention, only for the types they have been granted. They leave through a connector of the type `file_delivery` and its gate, which holds the signing keys and checks the address of the receiver at every call (`SCR-042`).
- An event that a subscriber does not know is acknowledged and ignored.
- A receiver that has to know whether it has everything hears it from the sender: once a minute the part says, for its own module, up to which time all events have arrived (`EventService/DeliveredUpTo`). What waits, has failed or is still being changed holds that time back. Only `reporting` needs it today (`RPT-005`).

## 3. Requirements

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `ARC-076` | A part **MUST** accept an event only from the part of the module that defines its type. | S | High | WIP |
| `ARC-077` | A module **MUST NOT** move money, change a right or release personal data on the word of an event alone. | R, S | High | WIP |
| `ARC-070` | Every event type **MUST** have a schema, a defining module, and an example in the repository. A type or field **MUST NOT** be removed or change its meaning within a major version. | C | Medium | WIP |
| `ARC-071` | The build **MUST** reject an event schema that contains a field classified as personal or secret. | U | High | WIP |
| `ARC-072` | An event **MUST** reach modules within 1 s and the app stream within 2 s of its commit for 95% of events at peak load. | L | Medium | SPEC |
| `ARC-073` | A webhook **MUST** carry an ID, a time and a signature over both and the body; receivers can reject messages older than 5 min. Secrets **MUST** be replaceable without a gap. | C, S | High | WIP |
| `ARC-074` | Failed deliveries **MUST** be visible to staff and **MUST** be repeatable individually and in bulk. | I | Medium | WIP |
| `ARC-075` | The app stream **MUST** resume after an interruption from the last event received, for at least 24 h; after that the app reloads its data. | I, F | Medium | SPEC |

## 4. Settings

| Key | Default | Bounds | Set by | Change |
|---|---|---|---|---|
| `events.maxAttempts` | 12 | 3–30 | Installation | Live |
| `events.retention` | 30 d | 7–400 d | Installation | Live |

The events of each module are listed in its file.
