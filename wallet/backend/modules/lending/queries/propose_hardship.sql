-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

UPDATE lending.hardship SET state = 'proposed', option_code = $2, version = $3,
    outstanding = $4, rows = $5::text::jsonb, proposed_by = $6, answer_by = $7::text::date
WHERE id = $1::text::uuid AND state = 'requested'
