-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO accounts.note (entry_id, party_id, note) VALUES ($1, $2, $3) ON CONFLICT (entry_id, party_id) DO UPDATE SET note = excluded.note
