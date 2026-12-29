-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO merchants.request (caller, operation, key, content, answer)
VALUES ($1, $2, $3, sha256(convert_to($4, 'UTF8')), $5)
