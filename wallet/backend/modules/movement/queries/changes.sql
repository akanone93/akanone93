SELECT from_state, to_state FROM movement.transition WHERE movement_id = $1 ORDER BY seq
LIMIT 100
