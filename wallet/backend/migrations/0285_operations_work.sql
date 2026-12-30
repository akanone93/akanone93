-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Work on items (OPS-044): drafts, comments and links. Comments and links are only added.
ALTER TABLE operations.item ADD COLUMN draft text;
CREATE INDEX item_list ON operations.item (kind, priority, deadline_at, id);

CREATE TABLE operations.comment (
    item_id text NOT NULL REFERENCES operations.item (id),
    note_id text NOT NULL,
    author text NOT NULL,
    at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    cause_id uuid NOT NULL,
    PRIMARY KEY (item_id, note_id)
);
SELECT kit.keep('operations.comment', 'history');

CREATE TABLE operations.link (
    item_id text NOT NULL REFERENCES operations.item (id),
    other_id text NOT NULL REFERENCES operations.item (id),
    cause_id uuid NOT NULL,
    PRIMARY KEY (item_id, other_id),
    CHECK (item_id <> other_id)
);
CREATE INDEX link_other ON operations.link (other_id);
SELECT kit.keep('operations.link', 'history');
