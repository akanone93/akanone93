# Events

## 1. Envelope

Events follow CloudEvents 1.0 in JSON, with Protocol Buffers as the schema of `data`.

| Field | Content |
|---|---|
| `id` | `evt_…`, unique; used to detect repeats |
| `type` | Name and major version: `movement.completed.v1` |
| `source` | `wallet/<institution>/<module>` |
| `subject` | ID of the aggregate the event is about |
| `time` | When the change was committed |
| `sequence` | Position within the aggregate, starting at 1, without gaps |
| `traceparent` | W3C trace context |
| `data` | IDs, codes, amounts and states. Never names, phone numbers, identity numbers or free text |

## 2. Delivery

```mermaid
flowchart LR
  M[Module change] -->|same transaction| O[(outbox)]
  O --> D[Dispatcher in role engine]
  D --> I[Modules]
  D --> A[App event stream]
  D --> H[Signed webhooks to partners and bank systems]
  D --> R[Read models and reports]
```

- Delivery is at least once. Order is kept for each `subject`; there is no order between subjects.
- A subscriber that fails is retried with growing delays. After `events.maxAttempts` the event moves to the list of failed deliveries, an alert is raised, and later events of the same subject wait.
- Outside receivers get webhooks signed according to the Standard Webhooks convention used by the platform, only for the types they have been granted.
- An event that a subscriber does not know is acknowledged and ignored.

## 3. Requirements

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `ARC-070` | Every event type **MUST** have a schema, a defining module, and an example in the repository. A type or field **MUST NOT** be removed or change its meaning within a major version. | C | Medium | SPEC |
| `ARC-071` | The build **MUST** reject an event schema that contains a field classified as personal or secret. | U | High | SPEC |
| `ARC-072` | An event **MUST** reach modules within 1 s and the app stream within 2 s of its commit for 95% of events at peak load. | L | Medium | SPEC |
| `ARC-073` | A webhook **MUST** carry an ID, a time and a signature over both and the body; receivers can reject messages older than 5 min. Secrets **MUST** be replaceable without a gap. | C, S | High | SPEC |
| `ARC-074` | Failed deliveries **MUST** be visible to staff and **MUST** be repeatable individually and in bulk. | I | Medium | SPEC |
| `ARC-075` | The app stream **MUST** resume after an interruption from the last event received, for at least 24 h; after that the app reloads its data. | I, F | Medium | SPEC |

## 4. Settings

| Key | Default | Bounds | Set by | Change |
|---|---|---|---|---|
| `events.maxAttempts` | 12 | 3–30 | Installation | Live |
| `events.retention` | 30 d | 7–400 d | Installation | Live |

The events of each module are listed in its file.
