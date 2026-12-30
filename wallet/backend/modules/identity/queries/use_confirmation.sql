-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
INSERT INTO identity.used_confirmation (hash, session_id) VALUES ($1, $2)
ON CONFLICT DO NOTHING
RETURNING session_id
