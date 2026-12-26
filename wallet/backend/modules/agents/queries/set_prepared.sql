-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE agents.agent SET suitability_passed = true, etag = etag + 1,
    prepared_by = prepared_by || string_to_array($2, ',') WHERE row_id = $1
