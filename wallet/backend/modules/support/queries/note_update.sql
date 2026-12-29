-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO support.desk_update (conversation_id, update_ref, position) VALUES ($1, $2, $3)
ON CONFLICT (conversation_id, update_ref) DO NOTHING
