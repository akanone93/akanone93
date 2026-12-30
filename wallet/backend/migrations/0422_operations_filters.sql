-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Saved filters of a person (OPS-111). The address of a portal page carries these codes, so
-- the database takes none that could be a number of a person.
CREATE TABLE operations.filter (
    cause_id uuid NOT NULL,
    id uuid PRIMARY KEY,
    owner text NOT NULL CHECK (owner ~ '^stf_'),
    name text NOT NULL,
    page text NOT NULL,
    codes text[] NOT NULL CHECK (cardinality(codes) BETWEEN 1 AND 20),
    ended boolean NOT NULL DEFAULT false,
    CHECK (array_to_string(codes || name || page, ' ') !~ '([0-9][^a-z ]*){4}|@')
);
CREATE UNIQUE INDEX filter_name ON operations.filter (owner, name) WHERE NOT ended;
SELECT kit.keep('operations.filter', 'state');
