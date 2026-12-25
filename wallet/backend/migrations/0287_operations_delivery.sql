-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- How far the chain has reached the watch (OPS-071, 074): only added. The entries
-- themselves wait in the audit table until then.
CREATE TABLE operations.delivery (
    seq bigint PRIMARY KEY REFERENCES operations.audit (seq),
    cause_id uuid NOT NULL
);
SELECT kit.keep('operations.delivery', 'history');

-- When an action was first sent to its owner, to tell of one that got no answer (OPS-035).
ALTER TABLE operations.action ADD COLUMN sent_at timestamptz;
CREATE INDEX action_sent ON operations.action (sent_at) WHERE state = 'sent';
