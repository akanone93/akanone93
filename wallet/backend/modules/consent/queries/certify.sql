-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT k.party FROM consent.certify($1::text::uuid, $2) AS k (party))
SELECT d.party FROM done AS d
