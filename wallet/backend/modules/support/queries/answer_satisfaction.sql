-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE support.satisfaction
SET score = $3, answered_at = transaction_timestamp()
WHERE subject_id = $1 AND owner = $2 AND score IS NULL
