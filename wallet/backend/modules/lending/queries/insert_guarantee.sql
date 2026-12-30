-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

INSERT INTO lending.guarantee (id, application_id, offer_version, borrower, party_id, code_hash)
SELECT $1::text::uuid, a.id, $3, a.borrower, a.party_id, $4
FROM lending.application AS a WHERE a.id = $2
