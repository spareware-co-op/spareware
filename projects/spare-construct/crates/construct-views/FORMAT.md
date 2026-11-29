# Views, version 1

A published format under [EXTENDING.md](../../../../EXTENDING.md), section 3, read with the [cloud format](../construct-model/FORMAT.md) whose element record it uses unchanged, the [parameter values](../construct-params/FORMAT.md) it stores, the [level ties](../construct-levels/FORMAT.md) it shares and the [phase fields](../construct-phases/FORMAT.md) it holds. **We may stop writing an old version. We never stop reading it.** [`src/view.rs`](src/view.rs) is the reader library.

## A view

A view is an element record like any other (the records in the database are the truth), of the views category. It has no shape: nothing builds it, and what it shows is a question asked of the model, never stored.

| Field | On a view record |
| --- | --- |
| `id` | The view's permanent ID |
| `document` | The document it belongs to |
| `kind` | `view` |
| `name` | The name people see: trimmed, not empty, unique in the document (compared exactly) |
| `level`, `placement`, `references` | `0`, `{"x":0,"y":0,"z":0}`, `[]` |
| `recipe` | `{"owner":"construct","schema":1,"op":"view","op_version":1,"args":{}}`: builds nothing; its `op_version` is this format's version |
| `props` | The entries below, and nothing else |

| `props` key | On | Value |
| --- | --- | --- |
| `@category` | Every view | `7000`, the views category ([construct-categories](../construct-categories/FORMAT.md)) |
| `@view.kind` | Every view | `choice:` and one of `floor_plan`, `ceiling_plan`, `area_plan`, `section`, `elevation`, `three_d`, `drafting`, `legend` |
| `@view.scale` | Every view | `whole:` and the `n` of 1:n, a whole number from 1 to 1,000,000, no leading zero: `whole:100` is 1:100 |
| `@view.detail` | Every view | `choice:coarse`, `choice:medium` or `choice:fine` |
| `@staging` | Every view | The view's own staging fields, as the [phases format](../construct-phases/FORMAT.md) spells them, as JSON text with the keys in this order: `{"created":"ph-a","demolished":null,"design_option":null}` |
| `@view.phasing` | A view with phase settings | The phases format's view settings as JSON text, keys in this order: `{"phase":"ph-b","filter":"show_new","choices":[{"set":"s","option":"o"}]}`; `choices` sorted by set ID. A view without the key shows every element whatever its phase |
| `@level`, `@level.offset` | A floor plan, a ceiling plan or an area plan | The level the plan is of, and `length:q0:0`: the tie construct-levels writes for any element, so a level is not deleted while a plan is of it |
| `@area.scheme` | An area plan | The ID of the area scheme whose areas and area boundary lines it shows and draws: the same key an area and an area boundary line carry their scheme under ([the rooms format](../construct-rooms/FORMAT.md), "Areas"). An area plan without it is refused on reading |
| `@view.range.top`, `@view.range.cut`, `@view.range.bottom`, `@view.range.depth` | A plan | The ID of the level each height is tied to |
| the same with `.offset` after the key | A plan | The height's offset from that level in stored length text (`length:q0:7680000` is 1,200 mm). Each pair is written together |
| `@view.line.x0`, `@view.line.y0`, `@view.line.x1`, `@view.line.y1` | A section or an elevation | The first and second end of its line in the plan, stored length text, in the project's frame |
| `@view.look` | A section or an elevation | `choice:left` or `choice:right`: the side of the line, walking from its first end to its second, that the view looks to |
| `@view.far` | A section or an elevation | How far it sees, square to the line: stored length text, above zero |
| `@view.graphics` | A view with graphics rules, never a drafting view or a legend | The rules, as JSON text, written only when the view has one: see "Graphics rules" below |
| `@view.crop` | A view with a crop, only a plan, a section or an elevation | The crop, as JSON text, written only when the view has one: see "Crop regions" below |
| `@view.hidden` | A view that hides a category | The numbers of the categories and subcategories the view does not draw, ascending, separated by commas (`100,300`), written only when there is one |
| `@view.filters` | A view with filters | The view's filters, as JSON text in priority order: see "View filters" below |
| `@view.overrides` | A view with an override | The view's per-element overrides, as JSON text: see "Element overrides" below |
| `@view.template` | A view tied to a view template | The template's ID: see "View templates" below |

Which keys a record has depends on its kind, and no other keys are allowed: a section with a `@level`, or a plan with a line, is refused. Lengths are construct-params' stored length text in its one spelling (`length:q0:` and the grid steps); the older whole-millimetre spelling is not accepted here, since no view was ever written with it. A view range's height is `height_of` of its level plus its offset (construct-levels), so moving a level moves every view range tied to it and no view record changes.

```json
{"id":"V-1","document":"DOC-1","kind":"view","name":"Ground floor plan","level":0,"placement":{"x":0,"y":0,"z":0},"recipe":{"owner":"construct","schema":1,"op":"view","op_version":1,"args":{}},"props":{"@category":"7000","@level":"L-1","@level.offset":"length:q0:0","@staging":"{\"created\":\"ph-a\",\"demolished\":null,\"design_option\":null}","@view.detail":"choice:medium","@view.kind":"choice:floor_plan","@view.range.bottom":"L-1","@view.range.bottom.offset":"length:q0:0","@view.range.cut":"L-1","@view.range.cut.offset":"length:q0:7680000","@view.range.depth":"L-1","@view.range.depth.offset":"length:q0:-3200000","@view.range.top":"L-1","@view.range.top.offset":"length:q0:14720000","@view.scale":"whole:100"},"references":[]}
```

A record that is not exactly as written is refused, never repaired: a reader names the record and why. The same view is always the same bytes.

## The rules a command checks

A view's name is unique in its document, compared exactly (`Plan` and `PLAN` are two names). A view range must run top, cut plane, bottom, view depth from high to low (equal heights are allowed), as the levels give them. A section's or elevation's ends are two different points and its depth is above zero. A view's staging and phase settings must name phases and options the document has. These bind what commands write; reading a document never applies them, so a document always reads. Whether a view stands in a document is asked with `View::check`.

## Through the edit log

The view commands are construct-api's [`cloud::views`](../construct-api/src/cloud/views.rs), listed with their arguments in the [cloud format](../construct-model/FORMAT.md): `view.create`, `view.rename`, `view.set`, `view.duplicate`, `view.delete`, `view.line.move`, `view.line.flip` and `view.elevation.create`. Each is one undo step, runs behind `model.edit` and takes the claim on the view it writes, and refuses in this crate's own words (`ViewError`). What they add to the rules above:

- A new view is 1:100 and medium detail unless given, and a new plan's range is its own level's, at 2300 mm (top), 1200 mm (cut plane), 0 (bottom) and -500 mm (view depth). A plan's `range` names any of its four heights as `{"level", "offset"}` with either part optional; one not named keeps what it has. Moving a plan to another `level` leaves its range where it is.
- A view's kind does not change, and an argument that is not its kind's (a `level` for a section, a range for a legend, a line for a plan) is refused, naming the kind. The line is `from` and `to` as `{"x", "y"}` typed lengths, `look` as `left` or `right`, `depth` as a typed length above zero.
<<<<<<< HEAD
- A name is unique among all the views of a document, whatever their kind, compared exactly. `view.set` or `view.rename` with what the view already has writes nothing and is no step.
- The element commands refuse a view, naming these. A level a plan is of, or one its range is tied to, is not deleted: construct-levels counts the ties under `RANGE_KEYS` ([`tied_to`](../construct-levels/src/levels.rs)). An undo that would leave a view on a level the model no longer has is turned back.
=======
- A name is unique among all the views of a document, whatever their kind, case aside. `view.set` or `view.rename` with what the view already has writes nothing and is no step.
- A section's or an elevation's line is moved by a vector with `view.line.move` (`by`, `{"x", "y"}` typed lengths) and turned to look to its other side with `view.line.flip`; each reads the line as it is when it runs, so two moves add up, and a move by nothing is no step. An elevation is made by the face of the building it shows with `view.elevation.create` (`face`: `north`, `south`, `east` or `west`; `from`, its line's left end as one faces the building; `width`, above zero; `depth`): the north elevation looks south at the north face, and its line runs from `from` `width` along the face, looking to its left. Neither takes any argument but its own.
- The element commands refuse a view, naming these (`element.move` of a section or an elevation names `view.line.move`). A level a plan is of, or one its range is tied to, is not deleted: construct-levels counts the ties under `RANGE_KEYS` ([`tied_to`](../construct-levels/src/levels.rs)). An undo that would leave a view on a level the model no longer has is turned back.
>>>>>>> origin/main
- Interim: a document stores no phases or design options yet. Until a job stores them through the log, a view's `staging` and `phasing` may name the two phases every project starts with (`phase-existing`, `phase-new`) and no design option exists to name, and every element is read as created in `phase-new` when a view is asked what it shows. A new view is created in `phase-new`.

The server reads them at `GET /api/projects/<project>/models/<model>/views` (a JSON list of `{id, name, kind, level, level_name, scale, detail, range, crop}`, by name) and `.../views/<view>` (`{view, cut, seen, beyond}`: the sorted IDs of the elements the view cuts, sees, and a plan sees below its bottom), behind `model.read`. A floor plan is drawn at `.../views/<view>/plan` (`{view, through, svg, skipped}`: the cut at the view range's cut height, printed at the view's scale by construct-drawing, and the elements it could not draw, each with the reason), by the server's `plan` module over the kernel builder; a server built without the kernel refuses it in words. A section or an elevation is drawn at `.../views/<view>/section`, in the same shape, by the server's `section` module: what it cuts (a section) and the outlines of what it sees beyond to its depth, kept to its line's two ends and to its crop, with the document's levels and grids where they cross it, named; a line not along a grid axis is refused in words. The second is [`list`](src/listing.rs) over the model's stored shapes, each box lifted by the height its level gives its base (the built row's `elevation`), the low corner rounded down and the high one up to whole millimetres.

## Graphics rules

A view holds graphics rules, per category and per subcategory (a category's number, as [construct-categories](../construct-categories/FORMAT.md) gives it): how it looks in this view where the view cuts it (`cut`) and where it sees it beyond the cut plane (`projection`). One JSON text under `@view.graphics`, keys in this order, no spare space, rules in ascending category, a rule never with neither edge:

```json
{"format":1,"rules":[{"category":100,"cut":{"pen":5,"pattern":1,"colour":[0,0,0],"fill":{"pattern":"concrete","colour":[90,90,90]},"halftone":false,"transparency":0,"shown":true},"projection":null}]}
```

| Part of a style | Value |
| --- | --- |
| `pen` | The line weight: a pen's number, in the model pens for a model, datum, analytical or import category and in the annotation pens for an annotation category ([construct-styles](../construct-styles/src/pens.rs)). It prints as thin or thick as the view's scale says |
| `pattern` | A line pattern's number (the project's line patterns) |
| `colour` | `[r, g, b]`, each a whole number from 0 to 255 |
| `fill` | A cut's fill, `{"pattern": <name>, "colour": [r, g, b]}`, or `null`: no rule about it, the element's material fills the cut. The name is one of `concrete`, `earth`, `glass`, `insulation`, `membrane`, `metal`, `plaster`, `steel`, `timber` (the drawing's own fill patterns). Always `null` on a projection |
| `halftone` | `true` or `false` |
| `transparency` | A whole percentage from 0 (solid) to 100 |
| `shown` | `false` hides it in this view |

A rule is a whole style for one edge, never a part of one: a command that names only some parts writes the rest from what the element looks like in that view at the time. A reader refuses any other spelling, a version other than 1, an unknown field, a rule in the wrong order or with no edge, and rules a view of its kind cannot hold: a drafting view and a legend hold none, and a three-dimensional view holds projection rules only. A view with no `@view.graphics` has no rules, which is every view stored before this part existed.

The rules a command checks, besides those above: the category exists and is not the views category; a cut rule only for a category that can be cut (a subcategory with its own flag, as the categories say); a fill only on a cut and only a pattern named above; the pen is in the pen table the category's kind uses; the line pattern exists; transparency is at most 100. These bind what commands write; reading a document never applies the ones that need the categories and the project's styles, so a document always reads.

**How an element looks in a view** (`construct_views::resolve`, the one rule, not stored). For an element of a category, and of a subcategory when it has one, on an edge, the answer comes from the first of: the subcategory's rule in the view for that edge; the category's rule in the view for that edge; the project's object style for the subcategory (its parent's where it has none of its own) or the category, which gives its pen for the edge, its colour and its pattern, with no fill, no halftone, no transparency and shown. The two edges are resolved apart. Every answer says which level gave it (`subcategory`, `category` or `project`) and carries the pen's printed width at the view's scale. A cut edge of something that cannot be cut is refused.

Through the log: `view.graphics.set` and `view.graphics.clear` ([cloud format](../construct-model/FORMAT.md)). Each is one undo step, runs behind `model.edit` and takes the claim on the view, and a set or a clear that changes nothing is no step. `view.duplicate` keeps the rules; the other view commands do not touch them, and the element commands refuse a view as before, so there is no way round the rules' checks. Read at `GET /api/projects/<project>/models/<model>/views/<view>/graphics`, behind `model.read`: `{view, rules, looks, pens, annotation_pens, line_patterns, fill_patterns}`. `rules` are the stored rules, each `{category, name, parent, cut, projection}`; a category with no rule is not listed there. `looks` lists every category the view can say anything about (all but the views category and its subcategories) with how it looks in the view now, `{category, name, parent, cuttable, annotation, cut, projection}` where each edge is `{style, width, origin}` straight from `resolve` (`width` the pen's printed width in micrometres at the view's scale; `cut` is `null` for what cannot be cut); the rest are what a rule may name: `pens` (`{number, name, width}` for the view's scale; `annotation_pens` likewise) and `line_patterns` (`{id, name}`) and `fill_patterns` (the names above).

**Drawn.** A floor plan's drawing (the server's `plan` module, over construct-drawing) asks `resolve` for every line and every cut fill it gives, through construct-drawing's `Looks` trait: a line is penned at the answer's printed width, colour and line pattern; a cut region's fill is the answer's fill pattern and colour where it has one, the material's own where it has none; halftone and transparency become one opacity written on the line or hatch (halftone is half strength, transparency takes its percentage off that; full strength writes nothing); a hidden category's lines and regions are left out, so nothing of it is hatched either. The drawing never works a look out a second way, and a view with no rules resolves to the project's object styles, so it is drawn in the same bytes as before rules existed.

Interim: a document stores no pens, line patterns or object styles yet, so rules are checked and resolved against our defaults (construct-styles' `default_metric`), and the fill patterns are the drawing's default set, named in this crate and pinned to the drawing's own by a test in the server. The jobs that store them replace those places and no stored view changes.

## View templates

A view template is a saved set of view settings that many views follow (CON-A8-F3-P4). It is its own element record, of kind `view_template`, of the views category, with no shape (nothing builds it, and no view or element command touches it: the element commands turn it back, naming `view.template.*`).

| Field | On a view template record |
| --- | --- |
| `kind` | `view_template` |
| `name` | Trimmed, not empty, unique in the document among templates (compared exactly) |
| `level`, `placement`, `references` | `0`, `{"x":0,"y":0,"z":0}`, `[]` |
| `recipe` | `{"owner":"construct","schema":1,"op":"view_template","op_version":1,"args":{}}` |

| `props` key | Value |
| --- | --- |
| `@category` | `7000` |
| `@vt.scale`, `@vt.detail` | The scale and the detail level, spelt as a view's `@view.scale` and `@view.detail` |
| `@vt.included` | The settings the template includes, by key, in the order `scale`, `detail`, `graphics`, `categories`, `filters`, separated by commas; `""` for none |
| `@view.graphics`, `@view.hidden`, `@view.filters` | As on a view, each written only when it has something |

A template holds the five settings a view has, whether included or not. **Tied:** a view whose record has `@view.template` follows the template: what it shows is its own settings with the template's included ones in place of them (`construct_views::ViewTemplate::apply_to`; `ViewTemplates::effective` does it for a document's views). Nothing is rewritten when the template changes, so every tied view changes in the same log entry as its template, and a drawing or a listing that asks the effective views never reads the template. The view's own name, kind, staging, overrides and the settings the template does not include stay its own. When a view is tied, its record is written with the included values copied in, so untying it (which writes the settings it was showing) changes nothing it shows. **Applied once:** the included settings are copied into a view that stays untied (`ViewTemplate::copy_into`).

Rules the commands keep: a tied view cannot change an included setting by itself. A `view.set` of a scale or a detail level, a `view.graphics.*`, `view.categories.set` or `view.filter.*` of a tied view whose template includes that setting is refused, in words naming the view, the template and the setting (`"Level 2 plan follows the view template Working, which sets its scale: change it in the template, or untie the view first."`). A template cannot be deleted while a view is tied to it (the refusal counts them). An undo that would leave a view tied to a template the document no longer has is turned back. A drafting view or a legend shows no model and takes no template. Where a view's kind cannot hold part of a template's graphics (a cut rule in a three-dimensional view), that part is left out of what the view shows, so one template serves every kind of model view.

Interim: view range and crop region are not settings of a template yet (a plan's range is its own; piece A79 adds crop regions to this crate).

## Element overrides

An override (CON-A8-F3-P6) is one element's look in one view: the parts of a style it names (`pen`, `pattern`, `colour`, `halftone`, `shown`, any of them), held by the view and put over what the element's category, the view's rules and its filters say. It changes nothing in the model or in any other view, and it is the view's own even when the view is tied to a template. One JSON text under `@view.overrides`, written only when the view has one: `{"format":1,"overrides":[{"element":"W-1","style":{"pen":5,"colour":[200,10,20],"shown":false}}]}`, in ascending element ID, never with an empty style, parts in the order `pen`, `pattern`, `colour`, `halftone`, `shown`, no spare space. `view.override.set` merges the parts it names over what the element already has in the view; `view.override.clear` takes one element's override away, or every override of the view when it names no element. An override of an element that is gone does no harm and is cleared with the rest.

## View filters

A filter (CON-A8-F3-P3 in the list of features, built here with templates) is a rule on a category and one of its parameters with a look of its own, held by a view or by a template. It names a category (a subcategory of it matches too), a parameter by its ID, an operator, a value in construct-params' stored text and the parts of look it gives (the style of an override). Operators: `equals` (the same value, text compared exactly), `contains` (text, a choice or a link holds the text, case aside) and `greater_than` (a length, area, volume, angle, number or whole number above the value; the same kind). An element that reads no value, or one of another kind, matches nothing.

**The order decides.** A view's filters are a list. For one element, the first matching filter wins each part of the look it names, and a lower matching filter gives the parts the higher ones leave: so a filter higher up beats one lower down, and an element override beats every filter. The answer is worked out whenever a view is drawn, from the element's parameters as they are then (through the same reading a shape and the properties panel use), never stored against an element, so a changed parameter changes the drawing at once.

One JSON text under `@view.filters`, written only when there is a filter: `{"format":1,"filters":[{"id":1,"name":"One hour","category":100,"parameter":"P-fire","op":"equals","value":"text:1h","style":{"colour":[255,0,0]}}]}`, in priority order, each `id` a whole number above zero and unique in the list (a new filter takes the next number above the highest), names unique in the list (compared exactly), no spare space. The commands check that the parameter is one the category has, that the operator fits the parameter's kind and that the style's pen and pattern exist.

## Through the log, templates, overrides and filters

`view.template.create` (from a view, or fresh at 1:100 medium), `.rename`, `.delete`, `.set` (scale, detail, which settings are included), `.update` (the template takes a view's settings), `.tie`, `.untie` and `.apply`; `view.categories.set`; `view.override.set` and `.clear`; `view.filter.add`, `.set`, `.remove` and `.move`; and `view.graphics.set` and `.clear`, `view.categories.set` and `view.filter.*` naming a `template` instead of a `view`. Each is one undo step, runs behind `model.edit` and takes the claim on the one record it writes; a command that changes nothing writes nothing and is no step. `view.duplicate` keeps a view's tie, hidden categories, filters and overrides. The arguments are in the [cloud format](../construct-model/FORMAT.md). Read at `GET .../view-templates` (each template with its settings, what it includes and the views tied to it), `.../view-templates/<template>/graphics` (as a view's graphics listing), `.../views/<view>/filters` and `.../view-templates/<template>/filters` (the filters in order, with the parameters and operators a new one may name), and `.../views/<view>/overrides`. The server's plan drawing gives each element its filters' and its override's look through construct-drawing's `Looks::look_for`, and merges the cut regions of only those elements that look alike.

## What a view shows

Not stored: `construct_views::list` answers it from the view and the model's elements (their category, box in whole millimetres in the project's frame, and staging), by the rules in that file's header: the category must be one a view draws (model and import categories), the phase rule is [construct-phases](../construct-phases/FORMAT.md)'s own, and the reach is the view range for a plan (cut, seen, beyond), the region of the line for a section or an elevation (cut, seen), and everything for a three-dimensional view. A drafting view and a legend show no model. Answers are sorted by element ID.

## Crop regions

A plan, a ceiling plan, a section or an elevation may hold a crop: the part of the view that is drawn. One JSON text under `@view.crop`, keys in this order, no spare space, written only when the view has a crop (a three-dimensional view, a drafting view and a legend hold none, and a record that has one does not read):

```json
{"format":1,"on":true,"shown":true,"region":{"rectangle":["length:q0:0","length:q0:0","length:q0:76800000","length:q0:51200000"]},"annotation":null}
```

| Part | Value |
| --- | --- |
| `format` | `1` |
| `on` | `true`: the crop applies, and the view's extent (the size a viewport takes on a sheet) is the region's box. `false`: the region is kept and ignored |
| `shown` | `true`: the region's outline is shown in the view. `false`: hidden. It changes no size |
| `region` | `{"rectangle": [x0, y0, x1, y1]}`: the lower left and the upper right corner, each a stored length, `x0` below `x1` and `y0` below `y1`; or `{"outline": [[x, y], ...]}`: a closed outline's corners in order, the last joined to the first, in the order they were given (either way round) |
| `annotation` | `null`, or a region as above: the crop of the view's annotation, apart from the model's |

The coordinates are the view's own: a plan's are the project's x and y; a section's or an elevation's are the distance along its line from the first end, and the height above the project's zero. An outline is exactly simple (the rules below). Any other spelling, a version other than 1 or an unknown field is refused when read.

The rules a command checks, besides those above: a rectangle's minimum is below its maximum on both axes; an outline has at least three corners, no corner twice in a row (the last then the first included), no two edges that cross, touch or lie along each other (neighbours meet only at their shared corner and do not fold back along each other) and an area above zero. They are decided with exact whole-step arithmetic, no float and no tolerance, and coordinates too large for it are refused as out of range. Reading a record applies them too, so a record always holds a crop that stands.

Through the log: `view.crop.set`, `view.crop.clear` and `view.crop.show` ([cloud format](../construct-model/FORMAT.md)). Each is one undo step, runs behind `model.edit` and takes the claim on the view; a call that changes nothing is no step. `view.duplicate` keeps the crop, the other view commands do not touch it, and the element commands refuse a view as before, so there is no way round the crop's checks. The server's view listing (`GET .../views`) gives each view's `range` (a plan's four ties, `{level, offset}`, and the `heights` they resolve to above zero, or `null`) and `crop` (`{region, annotation, on, shown}`, each region `{shape, corners}` in order, lengths as text such as `4000 mm`), `null` when there is none. A viewport on a sheet takes the box of the crop's region as its view's extent while the crop is on.

Not done yet: clipping the drawing to the crop. The drawing is the bytes it was; only a viewport's size follows the crop (decision note CON-A8-F1-P3).

A view with no `@view.crop` has no crop, which is every view stored before this part existed; it reads and draws as before.

## Later versions

More reserved keys will be added to this record on this record, read strictly as these are; version 1 records read as views with none of them, and graphics rules, crop regions, hidden categories, filters, overrides and a template's tie (above) are the first of them. The shared spelling of an element's staging fields for every kind of element is the job that wires them into records; until it lands, a view's is the `@staging` key above, read in one function.
