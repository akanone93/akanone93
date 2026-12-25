-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE cards.online_approval SET state = $2, answered_ms = $3, sent = $4
WHERE id = $1::text::uuid
