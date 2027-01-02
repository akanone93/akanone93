-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE cards.foreign_payment
SET reference = CASE WHEN $3::text IS NULL THEN 'unknown' ELSE 'known' END,
    reference_rate = $3, reference_minor = $4
WHERE connector = $1 AND clearing_ref = $2 AND reference = 'due'
