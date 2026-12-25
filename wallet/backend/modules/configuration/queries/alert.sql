-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO config.alert (kind, day) VALUES ($1, $2::text::date) ON CONFLICT DO NOTHING
RETURNING kind
