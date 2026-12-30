-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

INSERT INTO transfer.recall_sent (recall_id) VALUES ($1::text::uuid)
ON CONFLICT DO NOTHING
