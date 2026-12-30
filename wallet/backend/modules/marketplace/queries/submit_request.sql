-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE market.payment_request SET state = 'processing', movement_id = $2 WHERE id = $1
