-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT business.tighten($1, $2, $3::text::jsonb, $4::text::jsonb) AS outcome) SELECT d.outcome FROM done AS d
