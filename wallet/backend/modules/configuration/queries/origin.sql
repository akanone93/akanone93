-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT source_environment, encode(package_hash, 'hex'), going_back FROM config.release WHERE id = $1 LIMIT 1
