-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT k.record FROM consent.end_party($1) AS k (record))
SELECT d.record FROM done AS d
