-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

UPDATE lending.offer AS o SET opened_at = transaction_timestamp()
WHERE o.application_id = $1 AND o.version = $2 AND o.opened_at IS NULL
    AND o.valid_until > transaction_timestamp() AND NOT o.void
