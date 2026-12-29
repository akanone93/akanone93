-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE onboarding.data_review SET state = 'overdue', level_before = $2, lowered_to = $3
WHERE id = $1 AND state IN ('scheduled', 'reminded') AND due_on < $4::text::date - $5::integer
