-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO risk.silent_run (version_id, content_hash, rules, mandatory, ready_at)
VALUES ($1, $2, $3, $4, transaction_timestamp() + $5::bigint * interval '1 second')
ON CONFLICT (version_id) DO NOTHING
