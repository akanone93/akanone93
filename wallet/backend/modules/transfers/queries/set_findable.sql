-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

INSERT INTO transfer.preference (party_id, findable_by) VALUES ($1, $2)
ON CONFLICT (party_id) DO UPDATE SET findable_by = excluded.findable_by
