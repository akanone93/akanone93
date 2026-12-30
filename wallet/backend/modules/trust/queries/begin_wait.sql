-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO trust.payment_wait (movement_id, party_id, content, until_at, payee)
VALUES ($1, $2, $3, transaction_timestamp() + $4::bigint * interval '1 second', $5)
RETURNING until_at
