-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

UPDATE report.gl_delivery SET state = 'delivered', receipt_ref = $2, attempts = attempts + 1
WHERE business_date = $1::text::date AND state = 'queued'
