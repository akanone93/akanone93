-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

UPDATE lending.guarantee SET state = 'lapsed'
WHERE application_id = $1 AND state = 'invited'
