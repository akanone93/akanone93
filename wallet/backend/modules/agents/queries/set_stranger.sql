-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO agents.stranger_deposit (party_id, allowed) VALUES ($1, $2)
ON CONFLICT (party_id) DO UPDATE SET allowed = excluded.allowed
