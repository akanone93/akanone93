-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO risk.completed (movement, kind, source, destination, amount, completed_at, currency)
VALUES ($1, $2, $3, $4, $5, $6, $7) ON CONFLICT DO NOTHING
