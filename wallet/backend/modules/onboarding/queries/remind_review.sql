-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE onboarding.data_review SET state = 'reminded'
WHERE id = $1 AND state = 'scheduled' AND due_on <= $2::text::date + $3::integer
RETURNING party_id
