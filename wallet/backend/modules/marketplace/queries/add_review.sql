-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO market.review_item (partner_id, party_id) VALUES ($1, $2)
ON CONFLICT (partner_id) DO NOTHING
