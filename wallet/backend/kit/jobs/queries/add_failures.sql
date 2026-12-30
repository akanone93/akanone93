-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Puts several entries with one name into the list of failed jobs.
INSERT INTO {module}.kit_jobs AS j (name, key, content, trace, due_at, state, reason, ended_at)
SELECT $1, e.key, ''::bytea, $2, transaction_timestamp(), 'failed', e.reason,
    transaction_timestamp()
FROM unnest($3::text[], $4::text[]) AS e (key, reason)
ON CONFLICT (name, key) DO UPDATE
SET state = 'failed', reason = excluded.reason, ended_at = excluded.ended_at
WHERE j.state = 'open'
RETURNING j.id
