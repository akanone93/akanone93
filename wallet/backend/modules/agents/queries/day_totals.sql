SELECT f.outlet_id, sum(greatest(f.net_minor, 0))::bigint,
    sum(greatest(-f.net_minor, 0))::bigint
FROM agents.outlet AS o
JOIN agents.float_flow AS f ON f.outlet_id = o.outlet_id
WHERE o.agent_row = $1 AND f.at >= date_trunc('day', clock_timestamp(), 'UTC')
GROUP BY f.outlet_id
LIMIT 1000
