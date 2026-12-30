-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT code_mac FROM trust.stop_code WHERE party_id = $1
LIMIT 1
