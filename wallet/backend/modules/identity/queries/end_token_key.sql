-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
UPDATE identity.token_key SET ended_at = coalesce(ended_at, statement_timestamp()),
    broken = broken OR $2
WHERE name = $1 AND (ended_at IS NULL OR ($2 AND NOT broken))
