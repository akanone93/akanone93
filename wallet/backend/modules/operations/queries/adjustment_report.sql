SELECT a.id, a.state, a.reason_code, a.currency, a.amount,
    array_remove(ARRAY[a.preparer, a.first_approver, a.second_approver, a.ended_by], NULL)
FROM operations.adjustment AS a
WHERE (a.created_at >= to_timestamp($1::bigint / 1000.0)
        AND a.created_at < to_timestamp($1::bigint / 1000.0) + interval '1 day')
    OR (a.ended_at >= to_timestamp($1::bigint / 1000.0)
        AND a.ended_at < to_timestamp($1::bigint / 1000.0) + interval '1 day')
ORDER BY a.created_at, a.id
LIMIT 1000
