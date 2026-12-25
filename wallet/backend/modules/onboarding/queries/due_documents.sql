-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT d.id, d.object_ref FROM onboarding.document AS d
WHERE NOT d.deleted AND d.delete_after <= to_date($1, 'YYYY-MM-DD') ORDER BY d.delete_after LIMIT $2
