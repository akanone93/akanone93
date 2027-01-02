<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-->

# W-0039 Encrypted file store

**Status:** Accepted

## Context

Modules keep pictures and files in the object store of the operator. Their ports had no other side. The store is run by somebody else and may lie elsewhere, so it must neither read a file nor be able to pass one off as another.

## Decision

- One crate, `kit/files`, over `object_store` 0.14 in the S3 form (W-0013) with the features `aws-base` and `aws-lc-rs`. The HTTP client is hyper over rustls; `reqwest` is not built.
- Each file is sealed before it leaves the program: a fresh key of 256 bits for each file (AES-256-GCM), wrapped with the key of the area. The object holds version, key ID, wrapped key, nonce and ciphertext. The additional data binds format version, cell, area, reference and the owner that the module names.
- The store makes the reference from 128 random bits. The object name is area and reference.
- A write only where nothing is. A read stops at the greatest size of its caller. What is foreign, unknown, changed or cut is `NotFound`; no answer is `Unavailable`. Every call has a deadline and a bounded number of repeats and of calls at once.
- https with the CA file of the configuration only. Sealing keys are a file of lines `<ID> <64 hex>`: the greatest ID seals, all open. The access key is a file of two lines.
- A program joins it with `files.address`, `files.bucket`, `files.region`, `files.ca`, `files.accessKey`, `files.sealingKeys` and `files.place`, all or none.
- Before each write the residency table is asked for the class, `store` and `files.place` (`SCR-162`).

## Consequences

- Joined: `put`, `get` and `delete` of `onboarding`. Its `delete_after` has no other side yet, so no upload is stored yet. The port names no owner, so nothing but area and reference binds these files here; the module's own seal binds them to their document.
- Joined: the parts of the files of `reporting`. The module takes a reference from the store, writes it down and only then stores the part, bound to its run; the digest in the row is compared after reading; a job deletes in the store what no run keeps and then marks the row. A download first checks the right and writes the access record in a transaction, then reads the store and compares the digest.
- Not joined: `operations` reads the file of a bulk action that nothing stores. `support` keeps its files sealed in its own database and has no port of this store.
- `files.place` is a setting of the part. `SCR-162` wants a place proven by the machine or registered for the receiver; a store that is moved while the setting stays is not noticed.
- An object whose write was not answered can stay behind without a record of it.
- A missing bucket is a store that does not answer, never a missing or deleted file. A file whose storing was not confirmed is deleted at once. A program that ends between the two leaves a sealed object that no record names; finding those needs a comparison of the store with the records, which is not built.

## Alternatives considered

- Encryption by the store: its operator could read every file.
- `reqwest`, the client of the library: a second HTTP client and more libraries.
