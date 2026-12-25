SELECT a.prepared_by && w.who
    OR EXISTS (SELECT FROM agents.visit AS v
        WHERE v.agent_row = a.row_id AND v.staff_id = ANY (w.who))
    OR EXISTS (SELECT FROM agents.suitability_check AS c
        WHERE c.agent_row = a.row_id AND c.staff_id = ANY (w.who))
FROM agents.agent AS a, (SELECT string_to_array($2, ',') AS who) AS w
WHERE a.row_id = $1
LIMIT 1
