-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

UPDATE lending.hardship SET approved_by = $2, answer_by = $3::text::date
WHERE id = $1::text::uuid AND state = 'proposed' AND approved_by IS NULL
