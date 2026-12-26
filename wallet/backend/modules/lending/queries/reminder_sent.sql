-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

UPDATE lending.reminder AS r SET sent = true
WHERE r.loan_id = $1 AND r.anchor = $2::text::date AND r.step = $3
