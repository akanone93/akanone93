-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

UPDATE report.sar SET state = 'approved', sending_since = NULL
WHERE id = $1 AND state = 'sending'
