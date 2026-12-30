-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO market.mandate (id, party_id, partner_id, mini_app_id, approval_ref, currency,
    max_per_charge, max_per_period, period, valid_to, state)
VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, ($10::text)::timestamptz, 'active')
