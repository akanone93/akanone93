-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO migration.switch (party_id, state, since_ms, row_id) VALUES ($1, 'old_leading', $2, $3)
ON CONFLICT DO NOTHING
