-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
INSERT INTO identity.first_pin (session_id, party_id, entries) VALUES ($1, $2, $3)
ON CONFLICT (session_id) DO UPDATE SET entries = EXCLUDED.entries
    WHERE identity.first_pin.set_at IS NULL
RETURNING session_id
