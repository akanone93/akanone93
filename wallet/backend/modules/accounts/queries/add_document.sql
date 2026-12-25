-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO accounts.document (id, kind, party_id, account_id, movement_id, language, format, content, token_hash, token_sealed, short_code, created_at) VALUES ($1, 'receipt', $2, $3, $4, $5, $6, $7::text::jsonb, $8, $9, $10, timestamptz 'epoch' + $11::bigint * interval '1 millisecond') ON CONFLICT (party_id, movement_id, language) WHERE kind = 'receipt' DO NOTHING
