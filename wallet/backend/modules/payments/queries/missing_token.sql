-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE payment.token SET state = 'missing' WHERE purchase_id = $1 AND state = 'awaited'
