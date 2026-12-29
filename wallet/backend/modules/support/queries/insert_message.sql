-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO support.message (conversation_id, seq, id, author, body, attachment_id, created_at)
VALUES ($1, $2, $3, $4, $5, $6, $7)
