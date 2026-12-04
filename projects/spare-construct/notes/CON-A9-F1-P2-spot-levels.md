# CON-A9-F1-P2: Spot levels and coordinates stand on a host; what they read is worked out, never stored

**Status, 2026-12-04:** Decided for the build (piece A129, plan job 14.12). The crate `construct-dimensions` (`spot.rs`, `survey.rs`, `surface.rs`), construct-api's `cloud::spots`, the server's `/spots` route and the page's spot tools follow it; the stored form is in the crate's [FORMAT.md](../crates/construct-dimensions/FORMAT.md).

## The question

A spot elevation that is a typed number goes wrong the moment the floor is raised or the roof is sloped again, and a spot coordinate goes wrong when the survey point is set. The plan job (14.12) asks for spot levels and coordinates on floors, roofs and stairs, in plans and sections, that follow the model, read from a level or the project datum, and say so by name when what they read is gone.

## The decisions

- **A spot is an element record of the spot dimensions category, with no shape.** As a dimension is: records are the truth (main's ruling 7), `has_shape` is false for its kinds (`spot.elevation`, `spot.coordinate`), so regeneration passes it over. It is in one view (a plan, a section or an elevation) and stands on one host (a floor, a roof or a stair) at a point of the plan.
- **What it reads is never stored.** Each time it is asked, the height of the host's top over the point is worked out from the host's records as they are now, so a spot follows its host when it is raised, sloped or reshaped, and its level when the level moves. A spot keeps its point in plan: a host moved from under it is reported, not followed.
- **The arithmetic is exact.** A host's top face is flat pieces, each an outline of grid points and a plane through whole steps (a stair one for each landing and tread); where pieces overlap in plan, the highest is read. The height over a point is a fraction of whole numbers (`num-bigint`, MIT OR Apache-2.0, pinned, as in piece A81), taken to the nearest step once, a half up, and marked exact or not.
- **An elevation reads from a level or the project datum.** The datum is the zero every level's elevation is measured from; a level is stored by ID. The text is signed in the project's units: `+3150 mm`, `-200 mm`, `0 mm`.
- **A coordinate reads from the document's one survey point.** A record with a fixed ID holds a place in plan, the north and east the land has there and the angle to true north, anticlockwise from the plan's `+y`. A point's north and east are its offset turned clockwise by that angle, added to the place's: exact at whole quarter turns, else within half a step and 2^-70 of one (piece A89's bounded trigonometry). With no survey point set, north is the plan's `y` and east its `x`. Moving the survey point changes what every coordinate reads and no spot's record.
- **In a section or an elevation, a spot is placed by where along the drawing it is.** The command takes `across` (the drawing's x) and stands the spot on the first point of the host behind it along the way the view looks, as far as the view sees; it stores that point in plan, so the same record reads the same in every view. Only views whose line runs along a grid axis take a spot, as only those are drawn yet.
- **What cannot be read is a warning, in construct-warnings' shape.** `spot.host_missing`, `spot.off_host` and `spot.level_missing`, naming the spot and what is missing, and no value: never a wrong number. Deleting a host or a level is not blocked.
- **Commands, through the log.** `spot.create`, `spot.move`, `spot.level`, `spot.delete` and `spot.survey`: one undo step each, the same access check and claims as the element commands, refusals in the crate's words. The generic element commands are refused for a spot or the survey point, naming the command to use. A view that holds spots is not deleted, and an undo that would leave a spot in a view that cannot hold one is turned back.
- **A read-only view.** `GET .../views/{view}/spots` lists a view's spots with what each reads (stored length text and the person's units), its place in the view's drawing, its warnings, and the survey point, as of the log's head.

## Why

- Reading the host's top each time is what lets a spot follow a sloped roof or a raised floor and report a deleted one instead of a stale number.
- Storing a point in plan, not a place on a drawing, keeps one record true in plans and sections alike.
- Exact whole-number arithmetic means a spot agrees with the kernel to the step; the rounding is in one place and flagged.

## Not decided here

A spot on the site's toposolid (job 14.16) or on a wall's or a beam's top: each is one more host read in construct-api. The vertical datum (CON-A2-F3-P4) and a country's coordinate systems (CON-A2-F3-P3): one more key each on the survey point. A spot that moves with its host, spot styles (the value is shown in the project's units), and the spots' warnings in the project's warnings view (they are in the listing). Spot slopes are construct-detailing's (piece A86).

## The page

Spot Elevation and Spot Coordinate are on the Annotate tab, in the Dimension panel. In a plan, a click on a floor, a roof or a stair places a spot there; in a section, the tool is armed from the ribbon and a click on a cut host places it, or the host and the place along the drawing are typed and placed. The tool's palette picks the level an elevation reads from and, for a coordinate, sets the survey point. A picked spot's properties change its level and move it by typing its point (in a plan) or its place along the drawing (in a section); Delete removes it. The page works out no value: it asks the server for the open view's spots again whenever the log changes, and draws each mark and its text, or the warning in its place, as the server gave them. The two-browser test's section "Spot levels and coordinates" runs it in both pages.
