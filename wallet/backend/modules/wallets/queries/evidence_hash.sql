-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT sha256(convert_to($1, 'UTF8'))
LIMIT 1
