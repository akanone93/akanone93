-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT v.content, v.view_hash, v.documents_required::text
FROM lending.guarantee_view AS v WHERE v.application_id = $1 AND v.offer_version = $2
LIMIT 1
