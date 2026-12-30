-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO transfer.preference (party_id, instant_out) VALUES ($1, $2)
ON CONFLICT (party_id) DO UPDATE SET instant_out = excluded.instant_out
