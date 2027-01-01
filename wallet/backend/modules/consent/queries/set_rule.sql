-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO consent.retention_rule
    (category, period_days, start_event, action, law, minimum_days)
VALUES ($1, $2, $3, $4, $5, $6)
ON CONFLICT (category) DO UPDATE SET period_days = excluded.period_days,
    start_event = excluded.start_event, action = excluded.action, law = excluded.law,
    minimum_days = excluded.minimum_days
WHERE (retention_rule.period_days, retention_rule.start_event, retention_rule.action,
    retention_rule.law, retention_rule.minimum_days) IS DISTINCT FROM
    (excluded.period_days, excluded.start_event, excluded.action, excluded.law,
    excluded.minimum_days)
