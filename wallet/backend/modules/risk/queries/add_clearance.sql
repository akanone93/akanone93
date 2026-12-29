-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO risk.clearance (subject, list, entry, entry_fingerprint, person_fingerprint,
    first_staff, second_staff, valid_until)
SELECT $1, a.list, a.entry, a.print, $5, $6, $7,
    transaction_timestamp() + $8::bigint * interval '1 second'
FROM unnest($2::text[], $3::text[], $4::text[]) AS a (list, entry, print)
ON CONFLICT DO NOTHING
