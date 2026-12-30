-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
INSERT INTO identity.signal (kind, party_id, session_id, device_id, code) VALUES ($1, $2, $3, $4, $5)
