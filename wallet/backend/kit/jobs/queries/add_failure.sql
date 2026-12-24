-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Puts work that nobody may do unasked straight into the list of failed jobs.
INSERT INTO {module}.kit_jobs AS j (name, key, content, trace, due_at, state, reason, ended_at)
VALUES ($1, $2, $3, $4, transaction_timestamp(), 'failed', $5, transaction_timestamp())
ON CONFLICT (name, key) DO UPDATE
SET state = 'failed', reason = excluded.reason, ended_at = excluded.ended_at
WHERE j.state = 'open'
RETURNING j.id
