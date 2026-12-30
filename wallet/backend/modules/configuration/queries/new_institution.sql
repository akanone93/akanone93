-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO config.institution (id, code, legal_name, country, organisation_ref)
VALUES ($1, $2, $3, $4, $5) ON CONFLICT DO NOTHING
