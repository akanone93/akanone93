-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

UPDATE lending.cancellation SET told = true, told_after = told_after OR $3
WHERE loan_id = $1 AND notice_on = $2::text::date
