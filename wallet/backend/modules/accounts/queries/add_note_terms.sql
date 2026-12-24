-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO accounts.term (party_id, hash, source, entry_id) SELECT $2, decode(h.value, 'hex'), 'note', $1 FROM jsonb_array_elements_text($3::text::jsonb) AS h ON CONFLICT DO NOTHING
