# Drawings

Machines (`<name>.fsm`, with `<name>.fsm.layout`) and the SVG `fsm export` draws for them (`<name>.svg`), compared byte for byte by `tests/drawings.rs`: the examples, machines placed automatically (no place, or some), and edge cases of the drawing (the machine's top state, regions, loops, routes into and out of composite states, local transitions along a state's own border, anchors, colors, protocol machines, infinite coordinates, wide characters). Text is measured with the estimate (`geometry::estimate_width`).

After a change of the drawing: `FSM_UPDATE_DRAWINGS=1 cargo test --test drawings`, then check the SVGs. Other programs that draw these machines can check themselves against these files.
