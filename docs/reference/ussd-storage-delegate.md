<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: Apache-2.0
-->

# The storage delegate of text channels

What an institution builds to keep the data of its customers itself (`CHN-017`, `CHN-031`;
decided in [ADR-0128](../adr/0128-user-data-store.md)).

On a phone, a plugin keeps small things in the phone's storage: a saved form, a list of favourite
payees. A text channel has no phone storage. Each app chooses who keeps this data instead: Plux
(`userData: plux`) or the institution (`userData: institution`). In the second mode every read and
write goes to the institution's **storage delegate**, an HTTPS endpoint or a Plux Function, and Plux
stores none of it. This page is the contract, version 1. The Go package
`backend/internal/userdata/delegatetest` implements it for tests.

Changing the mode moves nothing. The app begins with an empty store, and what the other store holds
stays there.

## The exchange

| Operation | What it does | Changes data |
|---|---|---|
| `get` | Reads one record | No |
| `list` | Reads the records of a collection, in order | No |
| `put` | Writes one record, if nobody has changed it | Yes |
| `delete` | Deletes one record, if nobody has changed it | Yes |
| `export` | Reads all records of a person, for a data-subject request | No |
| `erase` | Deletes all records of a person, for a data-subject request | Yes |

The form is that of the [auth delegate](ussd-auth-delegate.md#the-exchange). Every call is
`POST {endpoint}` over mutual TLS (TLS 1.2 or later) with a JSON body and the headers
`Content-Type: application/json` and `Plux-Delegate-Version: 1`. The institution checks Plux's client
certificate; Plux checks the endpoint's certificate against the root the app registered. A Plux
Function receives the same body and returns the same reply.

A reply has the status `200` and a JSON object of at most 16 levels. A conflict is an outcome with
status `200`, not an HTTP error. Redirects are not followed. Plux waits 2 seconds
(`userData.delegateTimeout`) and reads at most 256 KiB (`userData.delegateResponseBytes`) unless the
app sets other limits. A person waits on the line meanwhile, so aim to answer within 100 milliseconds.

### Members of every request

| Member | Meaning |
|---|---|
| `v` | `1` |
| `op` | One of the operations above |
| `id` | A unique ID of the request, the same when the request is sent again |
| `app`, `environment` | The app and its environment, as the auth delegate gets them |
| `person` | Whose records: `{"userId": "…"}` with the identity your auth delegate returned, or `{"msisdn": "…"}` with the number in E.164 for somebody it does not know. Never both |

Keep the records of different apps, environments and persons apart. When a number becomes a
customer, their records do not follow by themselves; move them if you want them to.

### A record

| Member | Meaning |
|---|---|
| `collection` | The group the record is in, such as `plugin.wallet/notes`. It names a part of a plugin and no person |
| `key` | The record's name in its collection. It can be any text, also the empty one |
| `value` | JSON **as a string**, at most 16 KiB together with the key (`userData.recordBytes`) |
| `version` | Yours: 1 to 128 printable characters that change with every write |

**Keep `value` as it came**, byte for byte. Its form belongs to Plux and can change, and a database
that rewrites JSON would change numbers or the order of members. A text column is right.

**Versions** are how two writers do not overwrite each other. Any scheme will do, such as a counter
of the table or a random text, as long as a version is **never used twice** for the same key, not
even after the record was deleted and made again.

### `get`

```json
{"v": 1, "op": "get", "id": "…", "app": "…", "environment": "production", "person": {"userId": "cust-8841"},
 "collection": "plugin.wallet/notes", "key": "rent", "maxBytes": 262144}
```

```json
{"v": 1, "found": true, "value": "{\"n\":1,\"row\":{\"title\":\"Rent\"}}", "version": "7f3a"}
```

`found` is required. Without a record the reply is `{"v": 1, "found": false}`.

### `put`

The request has `collection`, `key`, `value` and the `version` it expects. **Without `version` the
record must not exist.** Check the version and write in one step, such as one `UPDATE … WHERE version
= …`, so that of two writers one wins.

```json
{"v": 1, "outcome": "ok", "version": "9c01"}
```

| `outcome` | Meaning |
|---|---|
| `ok` | The record is written; `version` is its new version |
| `conflict` | The stored version is another one, or the record is not there, or is there although the request names no version |
| `full` | You keep no more for this person. Plux does not count what you hold |

### `delete`

The request has `collection`, `key` and the `version` it expects. The outcome is `ok` or `conflict`.
Deleting a record that is not there is `ok`.

### `list`

The request has `collection`, `limit` (the most records to return), `maxBytes` (the largest reply
Plux reads) and, optionally, `after`: only records whose key comes **after** this text are wanted. A
text does not have to be the key of a record.

```json
{"v": 1, "records": [{"key": "rent", "value": "1", "version": "9c01"}], "next": "cmVudA"}
```

Return the records in ascending order of the **bytes** of their keys in UTF-8. In PostgreSQL this is
`ORDER BY key COLLATE "C"`. The order of a language, in which `a` comes before `B`, is not the same,
and Plux refuses it.

You may return fewer records than `limit`, and must when the reply would exceed `maxBytes`. Then set
`next` to a text of your choice, such as the last key in an encoding of yours. Plux sends the same
request again with this text as `cursor`, and you go on from there. On the last page `next` is
absent. A page with `next` has at least one record.

### `export` and `erase`

An administrator of the organisation can ask for everything that is held about a person, or have it
erased. Plux passes such a request on, once for each environment that has a storage delegate.

`export` has `maxBytes` and, for a further page, `cursor`. Its reply is that of `list`, with
`collection` in each record, over all collections of the person and in any order that stays the same
from page to page.

`erase` has no further members. Answer when the records are gone, with their number:

```json
{"v": 1, "erased": 12}
```

Plux records the number and when you said so, and keeps nothing else about the person. Erasing
somebody without records gives `0`. This covers only what the storage delegate keeps. Copies in your
backups and what else you know about the person are your own duty.

## When a request arrives twice

When the connection breaks before a response begins, Plux sends the request **once more, with the
same `id`**: a `get`, `list` or `export`, and a `put` or `delete` that names a version. It does not
repeat a `put` of a new record or an `erase`, nor any request after a timeout.

The first attempt of a write may have been carried out although its answer was lost. Store the `id`
of the request beside each record it writes, and answer `ok` with the record's present version to a
`put` whose `id` is stored there. Without this the person gets an error for a write that has worked.
Plux never takes a `conflict` after a repetition for a plain conflict, because the plugin would then
make its change a second time.

## When something is wrong

| What Plux sees | Error | What the plugin gets |
|---|---|---|
| No answer in time, no connection, a certificate that is not trusted | `PLX-5600` | A failure its action can handle |
| A status other than `200`, a redirect | `PLX-5600` | The same |
| A reply that is too large, or no strict JSON (a member twice, invalid UTF-8) | `PLX-5600` | The same |
| `v` missing or not `1`, a required member missing, a wrong type, an unknown `outcome` | `PLX-5600` | The same |
| A `value` that is not JSON in a string, a `put` that keeps the version it was to replace | `PLX-5600` | The same |
| Records out of order, twice, or more than `limit`; `next` empty or after a page without records | `PLX-5600` | The same |
| `conflict` after a repeated request | `PLX-5600` | The same |
| `conflict` | `PLX-5601` | The record is read again and the change made again, a few times |
| `full`, or a record over `userData.recordBytes` | `PLX-5602` | A failure its action can handle |

The errors name the member that is wrong and never quote the reply, a key or a person, so an
institution finds the details in its own log under the request's `id`. The [catalogue](errors.md)
describes each code.

## Check your delegate

`schema/testdata/ussd/storage-delegate/vectors.json` holds exchanges of requests and replies. Each
exchange begins with nothing stored for its person. Send its requests in order, give each an `id` of
its own, and compare the replies. A version in double braces, such as `{{1}}`, stands for whatever
your delegate returned at that place; put that text into the later requests that name it.

The file also lists replies Plux refuses. Beyond the vectors, test two writers at the same time, a
collection that takes several pages, and a request that arrives twice.

## How the contract grows

Within version 1 only optional members are added, to requests and to replies. Both sides ignore
members they do not know, and `null` in a reply means the same as an absent member. Names are
compared exactly, `Found` is not `found`. The values of `outcome` do not grow. Anything else is a new
version, which an app chooses when its institution is ready.

## What the institution must do

- **Accept only Plux's certificate.** Whoever can call the delegate reads and changes the data of
  every customer.
- **Do not log** `value`, `key` or `person`, and do not store the request bodies.
- **Encrypt what you store** as you do for other personal data, and decide how long you keep it. Plux
  sets no retention in this mode.
- **Keep it in the region you promise your customers.** Plux only passes the data on.
- **Return what you stored**, and nothing you derived from it: a plugin trusts it as its own.
