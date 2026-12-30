-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO onboarding.journey (code, version, country, kind, target_level, steps,
    effective_from, created_by)
VALUES ($1, $2, $3, $4, $5, $6, to_date($7, 'YYYY-MM-DD'), $8)
ON CONFLICT (code, version) DO NOTHING RETURNING version
