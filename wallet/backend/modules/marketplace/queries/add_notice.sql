-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO market.notice (partner_id, kind, subject, word) VALUES ($1, $2, $3, $4)
ON CONFLICT (kind, partner_id, subject) DO UPDATE SET word = excluded.word, state = 'waiting',
    since = date_trunc('milliseconds', transaction_timestamp())
