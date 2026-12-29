-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO support.case_outbox (complaint_id, kind, priority, reason, statement_id)
SELECT c.id, $2, $3, $4, $5 FROM support.complaint AS c WHERE c.id = ANY ($1)
