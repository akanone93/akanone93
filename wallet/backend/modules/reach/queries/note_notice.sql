-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO reach.language_notice (party_id, language) VALUES ($1, $2)
ON CONFLICT (party_id, language) DO NOTHING
