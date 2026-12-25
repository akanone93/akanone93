-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT h.id, h.from_team, h.note, h.at FROM support.handover AS h
WHERE h.conversation_id = $1 ORDER BY h.at DESC LIMIT 50
