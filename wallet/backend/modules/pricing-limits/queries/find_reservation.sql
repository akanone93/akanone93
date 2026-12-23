-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT movement_type, sent, sent_currency, received, received_currency, pricing.ms(at), state
FROM pricing.reservations WHERE movement_id = $1 LIMIT 1
