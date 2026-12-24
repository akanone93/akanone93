-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT id, code, legal_name, country, organisation_ref, state, suspended_functions, etag
FROM config.institution LIMIT 1
