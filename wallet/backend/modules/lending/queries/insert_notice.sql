-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO lending.notice (application_id, version, documents)
VALUES ($1, $2, $3::text::jsonb)
