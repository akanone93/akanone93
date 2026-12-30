-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO kit.migrations (number, name, hash) VALUES ($1, $2, sha256(convert_to($3, 'UTF8')))
