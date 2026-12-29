-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

DELETE FROM transfer.sender_block WHERE party_id = $1 AND blocked_party_id = $2
