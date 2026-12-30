-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE market.version SET revision = $3, artifact = $4, scopes = $5, capabilities = $6,
    addresses = $7, age_limit = $8, categories = $9, opening_hours = $10, link = $11
WHERE mini_app_id = $1 AND number = $2 AND state = 'draft'
