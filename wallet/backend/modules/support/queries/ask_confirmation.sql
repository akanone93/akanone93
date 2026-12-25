-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE support.call AS c SET confirmation = 'asked', confirmation_id = $3,
    confirm_until = date_trunc('milliseconds', transaction_timestamp())
        + make_interval(secs => $4::bigint), approval_id = NULL
WHERE c.id = $1 AND c.staff_id = $2 AND c.open_until > transaction_timestamp()
    AND (c.confirmation IN ('none', 'declined', 'expired')
        OR c.confirmation = 'asked' AND c.confirm_until <= transaction_timestamp())
RETURNING c.confirm_until
