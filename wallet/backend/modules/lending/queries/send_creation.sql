-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

UPDATE lending.creation AS c SET sent = true WHERE c.loan_id = $1 AND NOT c.sent
