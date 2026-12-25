-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE market.payment_request
SET state = 'reviewing', party_id = $2, quote_id = $3, quote_expires_at = ($4::text)::timestamptz
WHERE id = $1
