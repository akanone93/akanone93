-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT to_jsonb(d)::text FROM savings.deposit AS d WHERE d.verification_code = $1
LIMIT 1
