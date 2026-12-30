-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO agents.registration (application_id, customer_id, outlet_id, state)
VALUES ($1, $2, $3, CASE WHEN $4 THEN 'due' ELSE 'refused' END) ON CONFLICT DO NOTHING
