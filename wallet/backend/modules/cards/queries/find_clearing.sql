-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT c.content = sha256(convert_to($3, 'UTF8')) FROM cards.clearing AS c
WHERE c.connector = $1 AND c.clearing_ref = $2 LIMIT 1
