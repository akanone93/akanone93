-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Every member of a record (proofs §11.2). IDs, codes, sizes and hashes only.
ALTER TABLE watch.record
    ADD COLUMN instance text NOT NULL,
    ADD COLUMN module text NOT NULL,
    ADD COLUMN principal text,
    ADD COLUMN subjects text[] NOT NULL,
    ADD COLUMN number bigint,
    ADD COLUMN purpose text,
    ADD COLUMN result text,
    ADD COLUMN size bigint,
    ADD COLUMN cause text,
    ADD COLUMN trace text NOT NULL,
    ADD COLUMN source text;
