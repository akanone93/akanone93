-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO market.version (mini_app_id, number, revision, state, artifact, scopes,
    capabilities, addresses, age_limit, categories, opening_hours, link)
VALUES ($1, $2, $3, 'draft', $4, $5, $6, $7, $8, $9, $10, $11)
