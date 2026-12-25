-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE support.call_attempt AS a SET alerted_at = transaction_timestamp()
WHERE a.staff = $1 AND a.alerted_at IS NULL
