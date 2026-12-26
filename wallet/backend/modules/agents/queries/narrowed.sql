SELECT c.class_code, c.from_at FROM agents.class_notice AS c
WHERE c.agent_row = $1 AND c.from_at <= transaction_timestamp()
    AND c.shown_at <= transaction_timestamp() - $2::bigint * interval '1 second'
LIMIT 1000
