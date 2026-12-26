-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

UPDATE lending.provider_repayment SET reported = true WHERE movement_id = $1 AND NOT reported
