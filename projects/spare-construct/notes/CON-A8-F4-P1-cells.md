# CON-A8-F4-P1: The 3D view leaves out what the camera cannot see, by cell block

**Status, 2026-12-04:** Built (piece A128, plan job 15.5). The blocks are `app/core/view3d/blocks.js`, kept by the scene store (`store.js`, `cull(camera)`); the step that culls before each frame is `app/core/view3d/steps/cells.js`, registered with the registry's new `steps3d` kind and asked by `core/viewport3d.js`. Checks: `server/tests/browser/check_view3d_cells.mjs` and the two-browser section "The 3D view leaves out what the camera cannot see".

## The question

A big model in the 3D view: tens of thousands of items, most of them behind or beside the camera when a person stands inside it. The library already tests each item's ball against the camera every frame and sorts what is left, so what is outside is not drawn; but it walks every item to find that out, and that walk is the script time of a frame. How do we leave out what the camera cannot see without walking it, and without changing the picture?

## The decisions

- **Blocks of the server's cells.** Every slot the store writes is placed in the 40 m block (8 by 8 of the server's 5 m cells, and 40 m high) that holds the middle of its box, counted from the model's zero, not the store's origin, so a block is the same wherever the origin is. A block's box is the union of its slots' boxes, made again from them when a slot leaves or moves.
- **Before each frame, each block's box, a metre larger all round, is tested against the camera's view** (the library's own `Frustum.intersectsBox`). The slots of a block wholly outside are switched off by the batched mesh's own `setVisibleAt`; the library passes over a switched-off item before its ball test and its sort, so it never looks at it.
- **Blocks hide items; they are not batches of their own.** The design note had a batch for each block and paint. That multiplies the draw calls (blocks in view times paints, each with script of its own), and changes the order items are drawn in, which changes which of two faces at one depth shows. Hiding items keeps one batch for each paint, the calls and the order.
- **The same picture, pixel for pixel.** An item is left out only when its block's box, a metre larger, is wholly outside one of the camera's planes, so nothing of it could have been drawn (a metre is far beyond the card's rounding at any distance the view reaches). The library makes its list with a stable sort, so the items left keep their order. The two-browser section compares the canvas with the step and with a step that leaves nothing out: no pixel differs.
- **Only what changed is looked at.** With the camera still and nothing written, a cull tests the blocks and touches no slot; a block that changes sides, or has a slot placed in it, has its slots switched. A slot placed or moved since the last cull is drawn until the next one decides, so a frame drawn without a cull can only show more, never less. `cull(null)` draws every block, and a step that fails is answered that way: the frame is drawn whole.
- **The library's sort and per-item test stay on.** Turning the sort off saves script each frame (below) but changes which of two faces at one depth shows (piece A117 measured 73 pixels on the airport), which "the same picture" rules out. That is its own decision.
- **40 m**, the design note's measure. On ten copies of the airport side by side, 20 m blocks were no faster (three times the blocks to test, for 4% more items left out) and 80 m blocks were slower (blocks too big to leave out).

## What it gains (the airport, 4,641 elements as 7,241 items; and ten copies side by side, 46,410 as 72,410; this computer's graphics card, 1280 by 800, median of three runs)

| | before | after |
|---|---|---|
| Airport, standing inside: frame | 6.0 ms | 4.6 ms |
| Airport, standing inside: script | 3.4 ms | 1.9 ms |
| Airport, standing inside: items drawn | 129 | 129 |
| Airport, standing inside: frames a second, turning | 195 | 281 |
| Airport, whole: frame | 12.1 ms | 11.9 ms |
| Ten airports, standing inside: frame | 51.1 ms | 42.0 ms |
| Ten airports, standing inside: script | 38.5 ms | 29.0 ms |
| Ten airports, standing inside: items drawn | 22,942 | 22,942 |
| Ten airports, standing inside: frames a second, turning | 24.8 | 37.5 |
| Ten airports, whole: frame | 89.9 ms | 85.3 ms |

The items drawn are the same here: the library's own ball test already drops those items, and the cells take away its walk (ten airports, standing inside: 25,385 items walked a frame instead of 72,410). Fewer items are drawn where an item's ball reaches into the view but its block does not, as with a long wall behind the camera (the two-browser section). Drawing in software, as the two-browser test's browser does, the frame is the drawing's (airport inside 69 ms before, 66 ms after). With the library's sort off as well, ten airports standing inside take 13.9 ms of script a frame against 29.0 ms with it on: the next gain, if a different face at ties is accepted.

## Interim

Not built here: leaving out what is hidden behind solid parts (occlusion; the design note says only after measuring, and the airport inside draws 129 items once what is outside the view is left out), culling on the graphics card, and the sort off. The blocks are culled in script every frame; at hundreds of thousands of blocks a tree of blocks would replace the list.

## Why

- Hiding items through the batched mesh's own switch is the library's mechanism, not a second list of ours: what is drawn is still decided in one place, and the store keeps every batch as it was.
- A check that needs no browser (check_view3d_cells.mjs) runs the library's own list-making, so a change in the library that breaks the promise fails there in words.
