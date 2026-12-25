-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

INSERT INTO transfer.sender_block (party_id, blocked_party_id) VALUES ($1, $2)
ON CONFLICT (party_id, blocked_party_id) DO NOTHING
