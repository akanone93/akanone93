-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

UPDATE lending.hardship AS h SET state = 'agreed'
WHERE h.id = $1::text::uuid AND h.loan_id = $2 AND h.version = $3 AND h.state = 'proposed'
    AND h.approved_by IS NOT NULL
    AND h.outstanding = (SELECT l.outstanding FROM lending.loan AS l WHERE l.id = $2)
    AND h.version = 2 + (SELECT count(*) FROM lending.reschedule AS r WHERE r.loan_id = $2)
