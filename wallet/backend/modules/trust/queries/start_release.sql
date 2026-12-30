-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE trust.trusted_person SET released_at = transaction_timestamp() + make_interval(secs => $2::bigint)
WHERE relation_id = $1 AND scope_held AND released_at IS NULL
