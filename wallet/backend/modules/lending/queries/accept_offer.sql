-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

UPDATE lending.offer AS o SET accepted_at = transaction_timestamp()
WHERE o.application_id = $1 AND o.version = $2 AND o.accepted_at IS NULL
    AND o.opened_at IS NOT NULL AND o.valid_until > transaction_timestamp() AND NOT o.void
