-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO support.handover (id, conversation_id, from_team, to_team, staff, note)
VALUES ($1, $2, $3, $4, $5, $6)
