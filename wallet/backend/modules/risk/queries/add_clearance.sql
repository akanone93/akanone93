-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO risk.clearance (subject, list, entry, entry_fingerprint, person_fingerprint,
    first_staff, second_staff, valid_until)
VALUES ($1, $2, $3, $4, $5, $6, $7, transaction_timestamp() + $8::bigint * interval '1 second')
