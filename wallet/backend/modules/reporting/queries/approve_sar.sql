-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

UPDATE report.sar SET state = 'approved', approver = $2
WHERE id = $1 AND state = 'prepared' AND preparer <> $2
