-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO consent.part (request_id, module)
SELECT $1::text::uuid, m FROM unnest($2::text[]) AS m ON CONFLICT DO NOTHING
