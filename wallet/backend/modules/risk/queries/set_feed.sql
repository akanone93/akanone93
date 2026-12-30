-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO risk.feed (up_to) VALUES ($1)
ON CONFLICT (one) DO UPDATE SET up_to = greatest(risk.feed.up_to, excluded.up_to)
