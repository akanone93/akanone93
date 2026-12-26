-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO insight.tip (party_id, code, consent_no, shown_on)
VALUES ($1, $2, $3, $4::text::date)
