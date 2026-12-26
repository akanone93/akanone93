-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO agents.card_handout (envelope_number, outlet_id, actor_id, customer_id, at)
VALUES ($1, $2, $3, $4, $5) ON CONFLICT (envelope_number) DO NOTHING RETURNING handout_id::text
