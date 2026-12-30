-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

UPDATE lending.guarantee SET viewed_at = transaction_timestamp(),
    opened = CASE WHEN $2 = '' OR opened ? $2 THEN opened ELSE opened || to_jsonb($2::text) END
WHERE id = $1::text::uuid AND state IN ('invited', 'accepted')
