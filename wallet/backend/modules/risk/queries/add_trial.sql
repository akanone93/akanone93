-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO risk.trial (content_hash, result) VALUES ($1, $2)
ON CONFLICT DO NOTHING
