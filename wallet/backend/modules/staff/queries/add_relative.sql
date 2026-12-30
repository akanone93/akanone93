-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO staff.relative (person_id, party_id) VALUES ($1, $2)
ON CONFLICT (person_id, party_id) DO NOTHING
