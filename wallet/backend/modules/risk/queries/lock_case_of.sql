-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT id FROM risk.case_file WHERE subject = ANY($1::uuid[]::text[]) AND kind = 'screening'
ORDER BY id LIMIT 10 FOR UPDATE
