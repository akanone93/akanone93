-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

UPDATE migration.part AS p SET sealed = NULL FROM migration.run AS r
WHERE r.id = p.run_id AND r.ended_at < transaction_timestamp() - make_interval(days => $1) AND p.sealed IS NOT NULL
