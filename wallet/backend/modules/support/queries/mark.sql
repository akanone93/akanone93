-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO support.quality (conversation_id, mark, reason, staff)
VALUES ($1, $2, $3, $4)
ON CONFLICT (conversation_id) DO UPDATE SET mark = EXCLUDED.mark, reason = EXCLUDED.reason,
    staff = EXCLUDED.staff
