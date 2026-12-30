-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO config.activation_change (release_id, change_id) VALUES ($1, $2)
ON CONFLICT (release_id) DO UPDATE SET change_id = EXCLUDED.change_id
    WHERE config.activation_change.change_id IS NULL
