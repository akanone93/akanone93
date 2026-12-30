-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE payment.debit SET state = 'refused', reason = $2 WHERE id = $1 AND state = 'announced'
