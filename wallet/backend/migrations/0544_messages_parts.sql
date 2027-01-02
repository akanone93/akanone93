-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- The part of a copy of a person's data that `messages` keeps in the object store (CNS-045).
-- The row is written before the store is called, so that no file is there that no row knows.

CREATE TABLE message.personal_part (
    request_id uuid PRIMARY KEY,
    party_id uuid NOT NULL,
    reference text NOT NULL CHECK (reference ~ '^[0-9a-f]{32}$'),
    stored boolean NOT NULL DEFAULT false,
    removed boolean NOT NULL DEFAULT false,
    cause_id uuid NOT NULL
);
SELECT kit.keep('message.personal_part', 'state');
