-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO support.receiver_claim (movement_id, original_id, party_id, currency, amount)
VALUES ($1, $2, $3, $4, $5) ON CONFLICT DO NOTHING
