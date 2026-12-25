-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO insight.part (entry_id, position, party_id, consent_no, category, amount)
SELECT $2::text::uuid, u.position::smallint, $1, $3, u.category, u.amount
FROM unnest($4::text[], $5::bigint[]) WITH ORDINALITY AS u (category, amount, position)
