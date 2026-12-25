-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT settlement.batch_json(b)::text, b.id FROM settlement.batch b
WHERE ($1::text IS NULL OR b.counterparty = $1) AND ($2::text IS NULL OR b.party_id = $2)
    AND ($3::text IS NULL OR b.state = $3) AND ($4::text IS NULL OR b.kind = $4)
    AND ($5::text IS NULL OR b.business_date >= ($5::text)::date)
    AND ($6::text IS NULL OR b.business_date <= ($6::text)::date)
    AND ($7::text IS NULL OR b.id > $7)
ORDER BY b.id LIMIT $8
