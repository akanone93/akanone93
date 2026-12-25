-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO migration.notice (mark, at_ms) VALUES ($1, $2) ON CONFLICT DO NOTHING
