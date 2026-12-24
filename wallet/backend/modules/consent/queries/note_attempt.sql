-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO consent.use_attempt (record_id, used_at) VALUES ($1, $2) ON CONFLICT DO NOTHING
