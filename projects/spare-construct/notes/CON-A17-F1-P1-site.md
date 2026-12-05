# CON-A17-F1-P1: A site is its survey points; the ground, its solid and its contours are worked out, never stored

**Status, 2026-12-05:** Decided for the build (piece A133, plan job 14.16). The crate `construct-site`, construct-regen's `site_plan.rs`, `sites.rs` and `kernel/site.rs`, the engine seam's `Engine::polyhedron`, construct-api's `cloud::site` and the page's Site tool follow it; the stored form is in the crate's [FORMAT.md](../crates/construct-site/FORMAT.md).

## The question

A model needs the ground it stands on: a solid to cut pads and regions into later (pieces A136 and A137), and contours to draw in plan. The plan job (14.16) asks for a site made from points, contours in plan, and undo and redo, before survey files, sub-divisions, pads, graded regions and site sections build on it.

## The decisions

- **A site is an element record of the topography category, holding its points and nothing worked out.** Each point is an ID, a place in plan in whole grid steps, and an elevation from the project's zero. The recipe also holds the thickness under the lowest point, the material and the contour rule (an interval, and every how many contours a major one is). The ground's triangles, its outline, its bottom and its contours are worked out from the recipe each time they are needed, the same on every machine, so an edit is one point and an undo is one step.
- **A site stands on no level.** Its elevations are from the project's zero, so moving or renaming a level never moves the ground, and every floor plan shows it. `level.tie` and `level.top` are refused for a site, naming why.
- **The ground is the points' Delaunay triangulation, over their convex hull, with one tie rule of our own.** The triangulation is the spade crate's (MIT OR Apache-2.0, pinned), whose tests are exact on whole numbers this size. Where four points stand on one circle, as a survey's square grid always has them, either diagonal is Delaunay and the two give different ground: the one taken is the lower where the two cross, and where the four are on one plane, the one through the least point. So the same points give the same triangles in any order, wherever they stand.
- **Every corner is a grid point at a whole grid step of elevation, so each triangle is an exact plane.** Contours are worked on those planes exactly, as fractions of steps, and rounded once to the nearest step for drawing only.
- **The solid is one engine operation.** `Engine::polyhedron` builds one closed solid from flat facets: the ground's triangles, the outline flat at the bottom, and an upright side under each edge of the outline. One operation and one pass of the kernel's checker, however many triangles, where a loft of each triangle and a union of the pieces would be as many unions as triangles, each over the whole solid so far (a 45 by 45 grid ran for over half an hour that way). The facets close up because the outline is the surface's own edge; the engine refuses by name any that do not, and any it cannot check.
- **Limits, each refused in words:** at most 2,000 points (a 2,025-point grid builds in under 2 seconds in a debug build of the server; 10,000 points take 28 seconds, so the limit is raised only once real survey files are measured, piece A134); elevations within 20 km of the zero; a thickness above zero and at most 1 km; an interval from 1 mm to 1 km; a major count from 1 to 100; at most 1,000 contour elevations over a site's rise.
- **Commands, through the log.** `site.create`, `site.point` (adds a point, or moves one and gives it an elevation), `site.point.delete` and `site.set` (thickness, material, contour rule): one undo step each, the same access check and claims as the element commands, refusals in construct-site's words after the site's name. Each checks the site with the very reader and plan the builders use, so a site a command takes is one the builders take. `element.create` of a site and `element.set` of its recipe are refused, naming the command to use; a site is renamed and deleted as any element.
- **The stand-in edition does not build a site.** It answers UnknownOperation, as for any operation it does not know, and so does the browser's build of it, so the two never differ; the page draws the site's edge and contours from its filled recipe. The geometry kernel's edition builds its solid.

## Why

- Storing only the points is what makes a survey file (piece A134) and an edit by hand the same thing, and keeps undo one step.
- A tie rule that depends on neither the points' order nor their place means two people importing the same survey get the same ground, triangle for triangle.
- One polyhedron is what makes a real survey's thousands of triangles one fast exact operation instead of thousands of slow ones.

## Not decided here

Survey files (CSV and LandXML, piece A134), with a setting that trims the long thin triangles round an irregular edge instead of always taking the convex hull, shown live before the import. Sub-divisions (A135), building pads (A136), graded regions (A137), site sections and spot levels on a site (A138). A project's own material library (a site's material is the default library's until there is one). The site in the 3D view on the stand-in edition.

## The page

The Site tool is in its own Site panel on the Architecture tab. A click places a point at the elevation typed in the tool's palette, and Enter (or Make site) sends `site.create` with the thickness, material and contour rule typed there. A picked site (picked along its edge, so a click inside it still reaches what stands on it) shows its name, thickness, material and contour rule to change, every point to move, change or delete, a row to add one, and how many triangles and contours the server made; Delete removes it. The page works out nothing: it draws the edge and the contours, the major ones thicker and labelled, from the recipe as the server filled it, on every floor plan (the core registry's `everyPlan`, which lists sites by kind with each level's elements). The two-browser test's section "Site from points and its contours" runs it in both pages.
