# Errors

## 1. Form

Every failure of an operation is returned in one form. ConnectRPC carries it as an error detail; the plain HTTP interface returns the same fields as JSON.

| Field | Meaning |
|---|---|
| `code` | Stable code `WLT-NNNN`, used by one module for one cause. Programs decide by this field |
| `reason` | Stable name in capitals, for tests, logs and people who read them. Two modules may use the same name under their own codes |
| `message_key` | Key of the text for the person, translated in the plugin or portal |
| `message_args` | Values for the text: counts, amounts, instants, the name of a field, or a list of at most 20 names from the register of names. Never personal data, never free text |
| `retry` | `no`, `after` (with `retry_after`), `new_intention` (a new key is needed), or `read_state` (with `movement_id` or `record_id`) |
| `movement_id` | Only with retry `read_state`: the movement whose state must be read |
| `record_id` | As `movement_id`, for a step outside that belongs to no movement, for example a change of a card |
| `next_step` | Optional route or action that helps, for example `security/limits` |
| `trace_id` | For support |

A developer message in English is added only in the environment `test`.

## 2. Classes

| HTTP | Connect code | Used for |
|---|---|---|
| 400 | `invalid_argument` | The request is malformed or a value is not allowed |
| 401 | `unauthenticated` | No valid sign-in, assertion or signature |
| 403 | `permission_denied` | Signed in, but not allowed |
| 404 | `not_found` | Does not exist, or the caller may not know that it exists |
| 409 | `aborted`, `already_exists` | Version conflict, duplicate |
| 422 | `failed_precondition` | Understood, but refused by a rule: funds, limits, state |
| 429 | `resource_exhausted` | Too many requests |
| 500 | `internal` | A fault of the program. Nothing about its cause leaves the part |
| 503 | `unavailable` | A dependency is not available; nothing was changed |
| 504 | `deadline_exceeded` | No answer in time; the state must be read again |

## 3. General errors

| Code | Reason | When | Customer sees |
|---|---|---|---|
| `WLT-0001` | `INTERNAL` | An unexpected fault; always logged and alerted | Something went wrong. Nothing was charged unless a receipt is shown |
| `WLT-0002` | `INVALID_REQUEST` | A field is missing, malformed or out of range; the field is named | The field is marked with its rule |
| `WLT-0003` | `NOT_AUTHENTICATED` | No valid principal; pass, token or cell do not fit | Sign in again |
| `WLT-0004` | `NOT_FOUND` | The entity does not exist or belongs to someone else | This could not be found |
| `WLT-0005` | `NOT_ALLOWED` | The principal lacks the right, role or feature | This service is not available for this account |
| `WLT-0006` | `CHANGED_MEANWHILE` | The version sent is no longer current | The information has changed. Please check it again |
| `WLT-0007` | `KEY_REUSED` | An idempotency key was used with other content | — (programming fault) |
| `WLT-0008` | `STILL_RUNNING` | The first request with this key has not finished | Still working on it |
| `WLT-0009` | `TOO_MANY_REQUESTS` | A rate limit was reached | Too many attempts. Try again at the time shown |
| `WLT-0010` | `DEPENDENCY_UNAVAILABLE` | An external system or internal dependency is down | This service is not available at the moment. Nothing was charged |
| `WLT-0011` | `DEADLINE_EXCEEDED` | The request ran out of time | The result is not known yet. Check the history before trying again |
| `WLT-0012` | `APPROVAL_REQUIRED` | The operation needs an approval that is missing or too weak | Approval screen |
| `WLT-0013` | `FEATURE_DISABLED` | The institution has switched the feature off | This service is not offered |
| `WLT-0014` | `MAINTENANCE` | The institution or the installation is in maintenance | Maintenance until the time shown |
| `WLT-0015` | `ASSURANCE_TOO_LOW` | The device does not reach the integrity level needed | This phone does not meet the security needs of this service, with alternatives |
| `WLT-0016` | `STAFF_APPROVAL_PENDING` | A second person must approve; the request has been recorded | — (staff) |
| `WLT-0017` | `REDUCED_SERVICE` | The service level of the cell does not allow the operation ([recovery](../recovery.md) §5) | The text of the level: what works now and when the next news comes |
| `WLT-0018` | `STOPPED_FOR_SAFETY` | A stop order covers the person, account, module or exit | This is stopped for safety reasons, with the way to help |

## 4. Rules

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `ARC-064` | A refusal because of a pass, statement, permit or certificate **MUST NOT** tell the caller which check failed. The details go to the records of the watch. | S | High | WIP |
| `ARC-060` | Every error **MUST** come from one registry in code, generated into a reference page and into the Dart and TypeScript clients. An unregistered code **MUST** fail the build. | U, C | Medium | WIP |
| `ARC-061` | Every error that a customer can meet **MUST** have a text in every language of the institution, with a next step. | U | Medium | SPEC |
| `ARC-062` | An operation **MUST NOT** reveal whether a person, phone number, account or document exists to a caller who is not entitled to know it: the answer and its duration **MUST** be the same in both cases. | S | High | SPEC |
| `ARC-063` | An error returned after money may have moved **MUST** carry the movement ID and **MUST** tell the caller to read its state. | F | High | WIP |

A code whose table says `— (alarm)` never leaves the part by its name: a person receives `WLT-0012`, a program `WLT-0003`. `WLT-2659` and `WLT-2662` keep their names, because they tell a person only what to do next with the own phone.

Errors of a module are listed in the module's file, within its range in [../module-map.md](../module-map.md).
