-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE payment.purchase SET state = 'abandoned'
WHERE id = $1 AND state = 'prepared' AND quote_expires_at <= transaction_timestamp()
