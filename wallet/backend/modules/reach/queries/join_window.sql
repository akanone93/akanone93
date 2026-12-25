-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO reach.membership AS m (party_id, window_code, state) VALUES ($1, $2, $3)
ON CONFLICT (party_id) DO UPDATE SET window_code = excluded.window_code, state = excluded.state,
    updated_at = excluded.updated_at
