-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
INSERT INTO identity.guardian (party_id, guardian_id) VALUES ($1, $2)
ON CONFLICT DO NOTHING
