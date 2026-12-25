-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT withdrawn_by FROM trust.fraud_report WHERE id = $1
LIMIT 1
