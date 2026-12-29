-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
INSERT INTO identity.risk_challenge (session_id, way) VALUES ($1, $2)
ON CONFLICT (session_id) DO NOTHING
