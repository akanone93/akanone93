-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- The parts of the files of runs in the object store (W-0039). A row is written before the
-- store is called: what no run keeps is found by it, deleted in the store and only then marked removed here.

CREATE TABLE report.part (
    run_id uuid NOT NULL REFERENCES report.run (id),
    attempt integer NOT NULL CHECK (attempt > 0),
    position integer NOT NULL CHECK (position >= 0),
    reference text NOT NULL CHECK (reference ~ '^[0-9a-f]{32}$'),
    sha256 bytea NOT NULL CHECK (octet_length(sha256) = 32),
    stored_at bigint NOT NULL,
    removed boolean NOT NULL DEFAULT false,
    cause_id uuid NOT NULL,
    PRIMARY KEY (run_id, attempt, position)
);
SELECT kit.keep('report.part', 'state');
