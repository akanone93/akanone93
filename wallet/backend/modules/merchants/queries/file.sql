-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT replace(encode(convert_to($1, 'UTF8'), 'base64'), chr(10), ''),
    encode(sha256(convert_to($1, 'UTF8')), 'hex')
LIMIT 1
