-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO risk.list_state (list, version, published_at) VALUES ($1, $2, $3)
ON CONFLICT (list) DO UPDATE SET version = excluded.version, published_at = excluded.published_at
