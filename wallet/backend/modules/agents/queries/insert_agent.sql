-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO agents.agent (party_id, application_id, class_code, super_agent_id, state, exclusive,
    payout_account_ref, payout_rhythm)
VALUES ($1, $2, $3, $4, 'applied', $5, $6, $7) ON CONFLICT DO NOTHING RETURNING row_id
