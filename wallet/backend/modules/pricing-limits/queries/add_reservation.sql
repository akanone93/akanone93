-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO pricing.reservations
    (movement_id, movement_type, sent, sent_currency, received, received_currency, at)
VALUES ($1, $2, $3, $4, $5, $6, pricing.at($7))
ON CONFLICT (movement_id) DO NOTHING
