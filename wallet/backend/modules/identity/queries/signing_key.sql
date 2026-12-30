-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- The newest key that every part has known for the overlap ($1 seconds), and no other one. No
-- key for a session ($2) from before a break-in.
SELECT k.name FROM identity.token_key AS k
WHERE k.ended_at IS NULL
    AND k.listed_at <= statement_timestamp() - $1::integer * interval '1 second'
    AND NOT EXISTS (SELECT 1 FROM identity.token_key AS b, identity.session AS s
        WHERE b.broken AND s.id = $2 AND coalesce(s.signed_in_at, s.created_at) <= b.ended_at)
ORDER BY k.listed_at DESC, k.name
LIMIT 1
