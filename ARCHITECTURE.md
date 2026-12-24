# Architecture

[Design](Docs/Design.md) establishes the physical rules. [Play and reproduce](README.md) describes the current native prototype. See the [documentation index](Docs/README.md) for design studies, reference material and trial reports.

## Material identity

The smallest voxel is a material atom. Its bonds carry load. The owning object can change when those bonds break. Its material history follows it. Any optimisation that groups atoms must let us reconstruct their individual state when the next operation needs it.

Voronoi cells are the default. The ground uses clipped nearest-site polygons. [voronoi.rs](Engine/voronoi.rs) supplies staggered timber footprints with six transverse neighbours. Adjacent fibres share uneven end faces. Stone and flint use [three-dimensional sites](Game/material_cells.rs) displaced independently along all three axes at a nominal pitch of 4 mm. Each grain checks 26 candidate neighbours. Only a shared face with positive area carries a bond. The lower address supplies the same bisector for both sides. The contact search, occupied volume, exposed cavity and loose chip use those faces. A tilted bedding frame, local mineral variation and ore margins affect the work needed to break a bond. [stone_damage.rs](Tests/stone_damage.rs) integrates complete rocks and checks reciprocal areas, mass and replay.

Long unbroken lengths of wood have an implicit grain profile. A cross section gains explicit pages when bonds change. Large rocks acquire local tile addresses on demand. The earlier [resolution trial](Trials/FineMatter/README.md) compared equivalent dense and sparse layouts and tested finer wood, down to 1.25 mm. Its representative first strike, including activation, took 6.10 ms at 4 mm. That timing excludes the rest of the world and drawing.

| State | Owner | Contract |
| --- | --- | --- |
| Trunk, limbs, shoots | `tree_parts.rs`, `wood_grid.rs` | Keep tree identity, limb lineage, original grain coordinates, geometry and damaged bonds across cuts. |
| Rock and worked stone | `stone_damage.rs`, `edge_wear.rs` | A scar retains the source, removed addresses and residual work. A remounted edge retains its loss of reach and sharpness. |
| Player | `human.rs`, `player_physics.rs` | Store damage in moving section frames. Transfer the momentum lost in tissue to the corresponding rigid bodies. Keep the same frames for collision and falling. Hits, blood and lodged arrows go by the flesh that is drawn. |
| Blood | `circulation.rs`, `blood.rs` | Each packet belongs to the circulating supply, internal loss, a moving drop or a settled deposit. The [body tests](Tests/human.rs) check the totals and replay across saves. |
| Released material | `wood_debris.rs`, `forest.rs` | Account for the stump, every free body, chips and torn foliage. Preserve source and mass during flight and rest. |
| Soil | `matter.rs`, `bed.rs` | Store source intervals through excavation and deposition. Soil that has come to rest keeps only its substance and volume. Match bed, tool, airborne, boundary and nature's totals. |
| Slow change | `nature.rs`, `weathering.rs` | Creep, rebound, regrowth, sinking and rot follow the saved world clock in 16 batches, one visit every 64 seconds. Soil and grass are audited against a ledger in the save. |
| Grass and flowers | `grass_pose.rs`, `meadow.rs`, `blossoms.rs` | Root, bent pose, cut intervals and the flower head stay associated with the same stem through cutting, landing and further strikes. |
| Foliage | `leaf_geometry.rs`, `foliage_contact.rs`, `leaf_shear.rs` | Preserve each leaf's parent, material coordinates, site ranges, pigment and mass when bending or tearing. |
| Gathered objects | `artifact.rs`, `inventory.rs`, `assembly.rs` | Counts are views over particular objects. Joints keep their inputs. Bow stiffness, draw and drift use the selected limbs. |
| Construction | `housing_stock.rs`, `housing_art.rs`, `housing_contact.rs` | Fit the actual poles, stones and bindings. Use their geometry for obstructions. Return the same objects on removal. |
| Homesite | `home.rs`, `housing.rs` | Keep partial deliveries at the spindle. Derive the next fitting from installed and missing pieces. |
| Machines | `machines.rs`, `motor.rs`, `winch.rs` | Every part has a mass, a material and a place on a joint. Book each joule and each gram of gas, so that fuel equals work, friction, heat and exhaust. |

## Workshop, designs and construction

The selected face of a tool controls its contact span and area. `impact_estimate.rs` samples a prospective swing at 120 Hz through the same `sweepEdge` collision test as a real blow. The solid contour projects onto the first surface. The broken contour estimates spread from pressure and resistance. A change to the surface, viewpoint, grip or stroke invalidates the cached projection. In the workshop the contours follow the planned fracture or forging contact on the actual workpiece.

[fracture.rs](Game/fracture.rs) resolves a section as a set of parallel load paths. Contact direction, available work, section area, remaining cohesion and local material resistance determine which paths give way. Failed paths transfer load to survivors. A partly spent path remembers its work in material coordinates. Ductile iron can take a permanent set. Fitted surfaces record their component ranges and poses so damage follows each member or strand when a joint releases. Standing wood retains its distributed beam and fibre solver, including shocks at an existing notch that remove no fresh wood.

[cleavage.rs](Game/cleavage.rs) samples up to 896 recessed regions on an outcrop. A 32-sector estimate of the notched rim and underlying bed uses the measured depths, bedding and load angle. This approximates a single section around the impact. Deep undercuts and multiple overhanging pieces are outside that approximation. A side of the rock counts as a rim that has already let go. If no scored ring surrounds the blow, `beside_edge` casts 32 rays through the rock below the contact and looks for the thickest bed, up to 71 mm, that runs out through a side at 1.05 to 1.7 times its own depth. Open directions cost only their bed. The others tear a rim, which an existing groove makes shallower. Blows, thrown stones and the contact preview share this estimate. When the supports fail, a flood through positive-area grain faces finds the connected material. All outcrops share a budget of 2,048 link checks per simulation tick. At completion, the new skin, exact grain addresses, mass, composition and debris become visible together. Skin publication and contact indexing are synchronous. World saves preserve partial work and the position in an unfinished fracture. Loading replays only that prefix to reconstruct the queue and geometry.

After 120 ms of steady aim in the world, [impact_preview.rs](Game/impact_preview.rs) gives a single worker a bounded snapshot of the target. It reuses the mineral fracture walk, wood cut, shovel bite or joint damage calculation. Each update draws the exposed surfaces of cells expected to come loose and cancels shared edges to trace their outline. A partially cracked grain contributes only to the outline. For a scored outcrop the worker uses the same section estimate and projects a rim onto the original facets. It fills the patch in sectors if the primary section should separate. The preview omits the exact connected flood, secondary splits, falling pieces and cascading structural failures. The actual strike always solves against the live world.

The worker checks its budget between units of work. It aims for 220 µs per slice with 14 ms rests and stops at 8 ms of accumulated work time, 32 slices, 512 cell steps or 768 surface triangles. The time limits are cooperative and exclude the initial contact sweep, snapshot and drawing. Each stable aim submits one job to the shared background queue. The game polls the latest complete batch without blocking, keeps the last result until the aim changes and cancels stale work by dropping the receiver. The main view draws the translucent marks in one depth-tested pass.

[embers.rs](Engine/embers.rs) burns charcoal in a clay shaft. Air burns the coal to carbon dioxide, hot coal turns that into monoxide, and monoxide takes the oxygen out of the ore. The bed has one temperature. How its foot, its top and the leaving gas differ from it was fitted to a model of 22 layers. The energy of gas and solids includes what they could still give off, so an implicit step balances air, gas, coal, ore, clay and radiation without a separate heat of reaction. [laws.rs](Tests/laws.rs) checks mass, energy, gas analysis and independence of the step.

`industry.rs` stores the installed pieces, the bed, the waiting charge and cart cargo with their site. Ore stays a whole piece until the shaft takes it in. The fire advances in 250 ms steps with the world and never faster. Somebody has to stand at the bellows, host or guest. It breathes the air of its place and returns gas and heat to the air of a closed room, while what shines goes to the walls. Lumps keep their temperature on the way in and out, and cool in a heap beside the shaft while they wait. The bed counts one mean heat capacity for each substance, and loose things one that rises with temperature. For slag the two differ by about a tenth. Monoxide burns above the mouth once the gas leaves hotter than 880 K. Drawing splits the bed into iron and a cinder of slag and unreduced ore, to the milligram.

[heat.rs](Game/heat.rs) brings everything loose or built in towards the temperature around it once a second, whoever holds it: by its own mass, substance and skin, through the local air, the wind, radiation or water. A blow passes heat into the hammer and into the stone below. In a closed room the air takes only what touches it, one thing after another, so it never gives more than it holds. The same pass lists what shines, and books char at once by the heat that reaches them. Clay appears with the frame, wood chars at once without gas or heat of its own, and nothing burns people or sets anything on fire yet. [heat.rs](Tests/heat.rs) covers smelting, stopping half way, cooling, saving, what comes out of a furnace, and closed rooms. `handcraft.rs` forges a head in the six passes used for stone. It draws the lump to the proportions of the head, presses in each face and rescales to the original volume, so no metal is lost. `forging.rs` deforms the mesh around the aimed point and preserves volume. This is a local deformation model. The two projects use fixed fitting orders and cart rollers turn from measured travel. [physical.rs](Tests/physical.rs) exercises the path from hand-shaped stone through extraction, forging and moving cargo.

`material_work.rs` estimates a usable edge from adjacent triangle normals and their common span. It samples the top of the mesh to estimate a tip radius. The work view and `work_session.rs` share a guide and a specimen-specific cell field. At each sample, `shaping.rs` traces the guide normal out of the enclosing cell in both directions. Resistance, distance and exit angle decide which bond the tear follows. Free strikes can shift the intersection along an exterior edge. On closed sections that can be triangulated from the centre, [fracture_patch.rs](Engine/fracture_patch.rs) samples near the grain sites and flips internal edges to satisfy the local Delaunay condition. The rim stays connected to the original skin. Guided knapping constrains the rim and scraping limits the depth of the detour. Every other section, hollow, forked or bent, is covered by [cover.rs](Engine/cover.rs) from its true outline. Both halves receive the same facets with opposite winding. Work integrates their areas weighted by local bond resistance. Partial work stays at the same position and orientation.

The [USDA Wood Handbook](https://research.fs.usda.gov/download/treesearch/37427.pdf) describes directional wood properties. The [Tufts mineral guide](https://sites.tufts.edu/fellsgeology/files/2021/08/Chap3-Minerals.pdf#page=4) distinguishes cleavage and irregular fracture. The model uses these distinctions qualitatively. Wood and plant fibres use elongated cells with lower resistance along the grain. Cord uses a rotating bundle frame. Charcoal and slag have distributed weak sites. Ore favours bedding. Iron resists separation, with hardness and work affected by temperature and carbon content. Hot iron flows under a forging blow. These are effective gameplay scales and coefficients. [material_cells.rs](Tests/material_cells.rs) checks directional splitting, repeated loading, matching faces, material coordinates and conservation of individual constituents through wear. A transaction replaces the selected inputs only when the returned stock balances and fits.

Wood is cut to length as part of the work that needs it. [cutting.rs](Game/cutting.rs) walks each unforked run of a stem, tries legal crosscuts and asks the recipe's own check about the piece that would result. Wood that already fits comes first, then the cut that wastes least. It needs an axe. One `Outfit` holds the originals, the cut pieces and every offcut, so the menu, the preview and the craft agree, and a refused craft changes nothing. Offcuts of carried wood go back into the pack. Those of a felled log stay where they lie. [cutting.rs](Tests/cutting.rs) covers chopped, forked and carried stems to the milligram.

PackingLayout in `packing.rs` rasterizes each mesh into a rotated footprint. Occupied cells share a millimetre depth budget across matching layers. Fibres and cord bundle at reduced thickness. `inventory.rs` checks weight and spatial fit during transfers. The pack, baskets and shortcuts refer to identities, and the workbench uses a separate paged list so every layer remains accessible. Loading a hand-packed arrangement validates each saved placement directly.

Each landscape can hold one wind spindle. The wind pushes the vanes of a shaft from [rotation.rs](Engine/rotation.rs), and twisting the fibre holds it back, so a lull lets it run down and a gust brings it up to speed. The lengths of the two stems determine the turns needed for a splice. Each completed pair passes through `workshop::twist` and enters the same stock used to fit the house. A save keeps the hardware, queued pairs, rotational progress and delivered pieces in an optional block after the inventory layout. Idle rotation earns no credit. The post has a simple collision radius. The vanes and stacked supplies are visual and have no impact response. [home.rs](Tests/home.rs) checks both ownership and shelter, moving the player between gathering stops.

`panel_layout.rs` defines the rectangles that both `panel_art.rs` and `interface.rs` use. A drag records its source identity. Releasing over a destination rechecks ownership. Transfers between containers still go through the capacity and material checks in `storage.rs`. The workbench distinguishes real specimens, stand-ins and previous step references. A guide can replace a suggested piece only when the replacement fits the role. For equipment patterns the preview and the exchange use the same ordered specimens.

`blueprint.rs` separates portable steps from a world's active job. Roles can constrain material, dimensions, sharpness and a prior result. A saved design pins each included design to a revision. The active job stores expanded steps, completed identities and a site. A 512-entry notebook follows actual inputs back from the chosen result, including tools and binding stock. `workbench.rs` stages each step and maps pointer positions through the orthographic inspection camera to the nearest visible triangle. Repeated passes stop when the tool or target changes, work is incomplete, or the series ends.

`recipe_files.rs` writes version 2 JSON with `serde_json`. Import checks numeric bounds, operations, references, graph depth, loops and total expanded work before committing. Packages are limited to 8 MiB. The importer resolves dependencies first and forks conflicts without overwriting an existing revision. The personal library is independent of landscape saves. `make recipe-example` replays [a portable design](Trials/Survival/recipes.rs) from disk in each landscape.

`connections.rs` fits rigid pieces by testing sampled surface points against triangles. A binding retains the source parts and a strength estimate based on turns, diameter, grip and wear. A woven screen reserves fibre for the ends of both rails. Placed members use a ground seat or an earlier support and can share a reaction with a second bearing. Evaluate gravity from leaves to roots, then release overloaded or unsupported members in dependency order. Impacts, removal and changes in terrain can trigger another solve. The resulting surfaces participate in contact and overhead cover tests.

[Workshop checks](Tests/workshop.rs) exercise shaping, repeated passes, learning, wear, unbinding, saved work, hinges, lost supports and a free-built roof. [File checks](Tests/recipes.rs) cover dependency closure, reimport, conflicts and malformed input.

## One axe stroke through the engine

1. The input layer starts a stroke. `stroke.rs` sweeps the exposed flake edges on the equipped axe against the live tree surface as the player moves. A miss leaves the tree alone. The simulation advances actions at 120 Hz.
2. `wood_grid.rs` gives each tree a pattern of fibres with staggered Voronoi footprints and uneven cell heights. Neighbours share the same corners. `wood_atoms.rs` applies cutting work inside the edge sweep. Removed cells form chips according to their previous connectivity.
3. The most overloaded section sets the start of a crack. The crack advances through neighbouring fibres, weighing local weak points against the cost of splitting along the grain. Each fibre breaks at one height within a band around that section. The load redistributes as bonds fail. `kerf.rs` exposes the two sides of each broken face and keeps the axe notch open. Surviving fibres resist rotation and pullout. `rigid_motion.rs` uses the remaining stump surface for contact.
4. `stone_contact.rs` clips projected timber triangles against individual stone facets. A rock tip inside a face can support it even if all three corners clear the tip. Impact work can crush the contacting wood or split off a branch. `branch_failure.rs` uses the same crack solver for bending and pays for broken bonds from stored elastic energy.
5. `foliage_contact.rs` integrates pressure on the deformed faces of each leaf. Shared points bend around their attachment, slide against surfaces and transfer impulse to the branch. The junction experiences bending and shear. Failure transfers the original deformed triangles into debris. A separated branch inherits its shoot deflections and velocities before its first draw.
6. `soil_impact.rs` spends work through the layers of a column. A loose mixture uses the proportions of its constituents. The intact column has bands of varying strength and thickness specific to sand, loam, clay or gravel. Moisture affects the yield pressure. Each newly exposed layer must yield before the impact can carry deeper. Displaced material enters nearby columns and settles.
7. When a section rests, the player can cut it again, haul it, install it and reclaim it. [The timber path test](Tests/timber_path.rs) follows this sequence through a saved footing. [The landing test](Tests/landing.rs) checks both gentle and energetic contact, point clearance, mass and replay.
8. A resting body keeps its exact place until something beats its hold on the ground: friction over the first three millimetres, plus the soil beside its buried part. Blows by tools, thrown objects and blasts within one tick add up, and the next tick forgets what was not enough. Timber touching timber is judged contact by contact, so a log settling on another cannot shake it loose with its weight. Loose stones follow it without the soil. A piece cut in two settles anew, because the halves no longer carry each other. [seating.rs](Tests/seating.rs) covers twenty blows on a heavy log, a stick, lost supports, banked earth and timber on timber.

## Grass and leaves

`plant_sweep.rs` tests tool vertices up to the first hard contact. A boot or body has a finite radius. The moving edge, a projectile, a passing shin and a falling bough can produce different outcomes on the same plant. The [vegetation recording](Trials/Growth/README.md#reproduce) and [repeatable trials](Trials/Growth/README.md) cover both cutting and contact.

A grass blade has a jittered line of material sites at roughly 2.5 mm spacing along its rest length. The three bend segments compress motion. The material intervals along those segments retain their own identity. A cut locates the interface in the hit triangle and partitions the original taper. A shear test uses the width and local bond strength at that interface, including on detached strips. Differences of cumulative mass keep the total exact in micrograms. Bending, colour and shadows read the same pose. Only blades under load or recovering from it need extra bend records. A bloom follows its distal interval through flight and rest. Its petals still contribute to collision and mass.

`ClippedRibbon` reconstructs an interval in its own moving frame from the pose at separation. Another strike can divide a loose strip in flight or at rest. Both new frames meet at the cut. Normal pressure and tangential drag depend on orientation relative to the wind. The support test samples the actual edges and any petal vertices. Footsteps can wake settled strips. Changing the supporting soil or rock can release them again.

A folded leaf starts from a six-sided Voronoi footprint. Each plate has a stalk and a line of sites along its vein. A sharp contact is mapped through the deformed sheet to the nearest weak vein interval. `LeafShear` follows that interval at a different slope on each side of the midrib. The retained base and free tip share the source ID and own disjoint site ranges. Each fragment keeps its pigment, area and share of the mass in milligrams. Blunt contact can deflect a plate or overload its stalk. Detached leaves receive force and torque from air pressure across their triangles. Natural autumn litter enters the same debris system.

When fitting the staged shelter roof, `RoofGaps` projects the actual branches over the floor. It tests twelve rolls about each stem while holding the rail contact fixed. A temporary coverage estimate chooses the roll. The installed triangles decide whether a particular point is sheltered.

## Other contacts

The axe and pick compete for the nearest surface along the moving edge. A ground strike can sever grass on the way in. The [grass checks](Tests/trample.rs) distinguish a light brush, a landing, pinning by a trunk and complete separation at a cut. Broken intervals retain the source blade and the shape at detachment. Footprints load separate heel and toe patches. Standing on a raised stone keeps the soil below it out of that test.

Stone has no texture. Each rock, cobble and broken face has one colour, set by `Rock::tint` and `Rock::broken` in [boulders.rs](Game/boulders.rs), so it looks the same wherever it is carried. Ore is the exception. The shader draws the seam of `mineral::grade` on bedrock, and a piece that comes loose takes that colour along on its vertices. [stones.rs](Trials/Display/stones.rs) photographs all of these.

Stone and the tool share contact work. A chip leaves the same triangle skin used for the next collision. A worn flake has its own shape, removed mineral addresses and residual cracks. The handle uses its original mounting frame, so wear can shorten the working reach. [EdgeWear](Tests/edge_wear.rs) follows the damaged flake through removal, reassembly and reload. [Throw](Tests/throw.rs) checks a spinning projectile, the struck rock, a second throw into wood and a mid-flight save.

A shelter takes a hit through the actual fitted triangle. Its local wood solver can release part of a bearing pole. A support graph propagates the loss to other members. Freed timbers enter the same falling-body solver as a tree. Loose fittings, baskets and their contents retain the corresponding object records. They move through the same solver, so they push timber and rest on roofs and machines. The ground can only keep what lies on it, so an article that stops on top of timber rolls off first. Tools and stones in flight still use the swept path of `flight.rs` until they lose their speed. Small chips keep their own solver. [Ruin](Tests/ruin.rs) verifies all three landscapes.

## Machines, gas and fire

Three laws in `Engine/` know nothing about engines. [gas.rs](Engine/gas.rs) keeps a volume of mixed gas by its mass and energy, and lets it flow through an opening until the flow reaches the speed of sound. [burning.rs](Engine/burning.rs) lights a mixture at a point and moves the flame through it at the speed that its richness, heat and movement allow. [rotation.rs](Engine/rotation.rs) turns shafts, slides pistons, slips clutches and winds ropes. [laws.rs](Tests/laws.rs) checks them against textbook values.

[motor.rs](Game/motor.rs) and [winch.rs](Game/winch.rs) only connect those laws. Nothing in them says when to fire, how fast to run or how strongly to pull. The handle turns the crank. The piston draws air through a throat, which lifts petrol from its jet. The spark lights what is there. The same step then explains why the engine stalls under too much load, why it never starts in a vacuum and why a thin wall bursts. [motor.rs](Tests/motor.rs) runs those cases and adds up the energy.

[machine.rs](Engine/machine.rs) reads a machine: sizes, joints and closed solid parts. The model and the simulation share one list of sizes, so a longer crank in [engine.json](Art/Machines/engine.json) also changes the stroke. Joints repeat some of those sizes, and `build.py` refuses a machine where the two differ. [Build a machine](Art/Machines/README.md) explains the format. [machines.rs](Game/machines.rs) puts them into the world. Parts, the rope and the load on it block walkers, arrows, thrown stones and falling timber. A turning wheel injures an arm and is slowed by it. An edge cuts the rope. An arrow sticks in a wooden handle and turns with it. Whatever hits a moving part is met at the speed between the two, and the part gets back exactly the push that turned the object round. The books of the engine and the winch count that work.

Parts can break off, and the machine carries on with what is left of it. `Build::of` and `Gearing::of` read the works from the parts that are still there. An engine without a flywheel loses its inertia, one without a connecting rod no longer moves its piston, and a hoist without a sheave drops its load. Without its clutch the winch is on its own. A broken pipe lets the tank run dry. A burst cylinder leaves as fragments that weigh what it weighed and share the energy that the gas gave up. In a closed room an engine breathes the air of that room until it is used up. [machines.rs](Tests/machines.rs) and [motor.rs](Tests/motor.rs) check each of those.

[materials.rs](Game/materials.rs) is the one table of substances. Contact, fracture, weight and looks all read it.

[cloud.rs](Engine/cloud.rs) describes gas that can be seen, and `Shaders/Gas.metal` draws it after everything solid. `Cloud.drift` is how far the whirls have moved through the gas, not where the gas is. Burning gas also casts light on what stands near it. Frames without glowing gas, gas shade or worked metal use a shorter set of shaders. `World.focus` names what is looked at closely, and its shadows get a map of their own.

`--shot engine` films the first of these machines, and `bash Trials/Machines/Film.sh` renders it. [engine_exhibit.rs](Game/engine_exhibit.rs) works the handle and the clutch and moves the camera. Everything else in the picture comes from the simulation. `--blur 12` gathers twelve moments into each frame, as an open shutter would.

## Ground and performance

A new survival world spans 1000 by 1000 metres (generator revision 4). Revisions 1 to 3 are 240 metres wide and stay available with `--world-revision`. [Watershed](Game/watershed.rs) carves relief, rivers and lakes. [Ecology](Game/ecology.rs) reads slope, wetness, soil and shelter from the ground, picks a biome and settles which plant stands where, for the whole map at once.

[Plots](Game/plots.rs) grow that record into limbs, rock, finds and grass in squares of 20 metres within 60 metres of a person. Everything is appended, so an index held elsewhere stays valid, and a save names the plots in the order in which they grew. Beyond 100 metres from everybody, plants that nobody touched give up their wood and later regrow the same. Trees that hold timber or arrows stay. Moving objects wake the land ahead of them. [FarLand](Game/far_land.rs) draws the rest from its records.

A mesh vertex names its anchor with 16 bits. Once 65,535 rocks and flowers have an anchor, later rocks no longer follow dug ground and later land has no flowers. Dug ground keeps its detailed pages wherever it is, so memory grows with the area that has been dug.

A [soil column](Game/matter.rs) has up to three layers of its own: litter under trees, topsoil or gravel, and clay. Digging takes them from the top. Litter is light and soft, and nature renews it. Wood that has [rotted](Game/weathering.rs) past the point where it holds little carries moss and shelf fungi, which are part of its mesh.

[WorldGenerator](Game/world_generator.rs) supplies global climate, relief and drainage fields. [Valley](Game/valley.rs) gives specimens deterministic identities and checks dry footing, headroom and a walkable route near the origin. It leaves the original resource distribution intact. See [the field tests](Trials/Landscape/README.md).

The generated bed uses signed site coordinates and 10 m draw pages. Activating a site creates its soil column on demand. Each edit dirties the affected panels on both sides of a boundary. [PageManager](Game/page_manager.rs) prepares detailed geometry in the background. The renderer releases distant buffers. Soil edits, activated columns, objects and physics remain resident. The skyline beyond the playable region is scenery.

[WaterSystem](Game/water.rs) tracks depth and signed flux on a half-metre grid. Two substeps per 30 Hz tick limit transfers to the available water. In a wide land, tiles of 8 metres fall asleep once their depth holds for ten seconds. A sleeping tile carries its average flow, keeps count of what that adds up to and settles it when it wakes. Springs, open boundaries and soil displacement enter the volume accounting. Eight samples across a face approximate openings between rock and fitted members. Pressure and current contribute to joint loads. Submerged timber receives buoyancy and drag at sampled limb positions. The player slows in shallows and swims in deep water. This model has one free surface per cell and no erosion or drowning.

Generated archives identify the seed and generation revision before decoding the world. Untouched natural clusters come from the seed. Edits retain material provenance and the records of changed objects. Water depth and flux, assemblies, hinges and moving timber resume together. An incompatible generator revision fails to load. Classic files keep their original header.

In the classic landscapes, `Bed` spans 50 by 40 metres. It includes the entire walking range and a margin. Its 512,000 Voronoi columns have stable addresses and store provenance through digging and deposition. A volume unit is one cubic millimetre. The horizontal sampling pitch is 62.5 mm. [Valley](Tests/valley.rs) checks eight sites per scene, including the corners, through editing and reload. Distant untouched patches use fewer triangles with matching perimeter vertices. The physical contact surface remains available in full.

A moving branch gets a bending mode and a local stress calculation. Cross sections with independent load calculations run in parallel. The solver combines equal maxima in original grain order. Unchanged sibling branches keep reusable bounds on the stress in their intact sections. Flying fragments integrate independently against a frozen support surface. Landings enter the shared mesh in source order. A support edit reuses the local corners and inertia. Dense stone scars have an additional spatial index to keep nearby contact tests local.

The marks of an axe are worked out once for each piece of wood and then only posed, until the wood or its scars change. Settled chips are measured against changed ground side by side. When one picture covers several ticks, only the last tick refreshes the preview of the next blow, unless a swing is under way. [felling.rs](Trials/Performance/felling.rs) fells a large pine in a valley and prints how long ticks and pictures take.

Three [CPU replays](Trials/Contact/time.rs) of the cut and landing recorded 1,287 timed updates after staging. Median time was 1.78 ms, p95 was 15.19 ms and the worst update took 31.75 ms on M1 Pro. All runs had identical per-frame branch counts, wood loss, mineral loss, soil movement and active body counts. [Run one](Trials/Performance/v9-timing-1.csv), [run two](Trials/Performance/v9-timing-2.csv) and [run three](Trials/Performance/v9-timing-3.csv) retain the first staging frame separately at index zero. Staging includes tool acquisition and the preceding 22 strokes. These measurements include CPU geometry generation and exclude Metal and screen presentation.

## What remains approximate

- The simulation uses sectional bending and connected rigid bodies between local failures. Contacts between moving timbers use tapered axes. Standing trunks act as fixed supports. Waiting for timber to settle is still necessary before cutting it again. A calculated overload is a demand before fracture and can greatly exceed the stress the material ultimately carries.
- Each grass blade bends in three spans. Leaves shear across the vein or tear at the stalk. A pine plate approximates a spray of needles. These are thin surfaces with one-dimensional site ranges. Petals move with their head. Individual needles, water, wildlife and distant scenery have no atom-level fracture. Small airborne fragments can pass through one another. The mower follows sampled wheel heights. Its blade is a shaft with a motor that slows in thick growth and cuts badly when slow. Its wheels have no damage solver.
- Soil uses columns. The classic bed protects some root and foundation anchors and the outer rim. The generated bed permits excavation across page edges. Overhangs, caves and freely tumbling boulders need other models. The distant scenery beyond the bed is fixed.
- The workshop interpolates a single crack surface between sampled grain boundaries. Broad strikes use up to 22 by 22 interior samples. Guided cuts and folded or open contours use up to eight samples inward from each rim vertex. It preserves the seed, offset and measured constituents of a fragment, while detailed residual bond damage belongs to the impact solver. Knots, pores and mineral phases use effective parameters. These are approximations at millimetre scale, without laboratory calibration or a full plasticity model.
- Free placement in a valley distinguishes resting, embedding in soil and tying a joint. The classic builder treats a grounded post as anchored. The load estimate uses discrete seats, simplified lever arms and a vertical hinge axis. Cover samples nine rays. The older fixed house remains in the staged contact studies and practice scenes. Several field guides still use dedicated assembly routines for the equipment they describe.
- Gas in a chamber is well mixed, and a flame is a ball that the walls cut off. There are no pressure waves in the pipes. The oil film, the springs and the bending of parts have no solver of their own. A blow breaks a part across its longest side or not at all, and what the broken part carried stays where it was. The level of the petrol in the model doesn't sink. Wood chips and dropped objects don't touch machines or houses in the air. Machines stand where a scene puts them. They can't be built, moved or saved yet, and a world whose land grew around a yard, or whose rock broke beside one, refuses to be saved.
- A hit on a hand meets the palm and not each bent finger. Blood that runs over an open wound still follows the skin that was there. In live play a person who moves while they are looked into shows the cut of a moment ago, because each cut takes a tenth of a second or more beside the frames. Captures wait for it.
- Building support follows connections. Continuous stress in every knot and lashing remains open. Bulk wood release can round at the gram level before distributing milligrams. Leaf cuts and the timber accounting checks retain subgram remainders. Contact coefficients are experimental.

## Runtime and replay

The native window transfers exclusive ownership of the session to a simulation coordinator. Ordered input is drained before advancing the fixed 120 Hz clock. A slow presentation carries its outstanding ticks forward. Menu transactions take the session at a boundary, then perform generation, serialization and file operations on a bounded utility queue. A renderer in transit is the sole credit for preparing the next frame. The [render lane](Game/pipeline.rs) receives the prepared buffers, versioned uniforms and drawable. It can encode and submit while the next simulation advances. Synchronous rendering remains available for captures.

[Timber islands](Game/islands.rs) resolve candidate contacts against immutable surroundings and private peer responses. The coordinator validates the soil footprint, stone revision, disturbed endpoints and newly intersecting earlier poses in material order. A conflict invokes the ordinary contact solver. The [adaptive bounds](Engine/adaptive.rs) reject work only when geometry or section demand excludes contact or failure. Free rigid flight keeps the reference rotation and drift boundaries. Each hydraulic tile owns its east and south fluxes and includes a halo for both substeps. Structural components join at either a parent or a secondary bearing. Acceleration data is disposable. Reload reconstructs support paths, local surfaces and landed vertices in chip order.

See [adaptive engine verification](Trials/Performance/adaptive.md) for backend switches, replay tests, timings and release gaps.

`app.rs` owns AppKit input, the Game, View, Practice and Recipes menus and MetalKit presentation. `session.rs` loads scenes, captures state and writes saves. `practice.rs` stages each practice through the same actions used for the contact study. The Inventory and Crafting start uses the three gathering actions in `FieldRun::start`, opens the normal inventory and suggests the next recipe after stoneworking and twisting fibre. The actual recipes, choice of components and tool fitting are shared with survival. Each mode retains separate archives for the three landscapes and has its own save filenames. [play_modes.rs](Tests/play_modes.rs) checks the initial strikes and round trips between modes. `world.rs` advances the bed, meadow, interactions, forest and shelter before submitting geometry. The Rust simulation runs in tests without a window. Metal renders from its state. Geometry is generated locally.

`archive.rs` reads and writes a single world format, version 28. Any other version fails before replacing the live world. Outcrop chips refer to the rock’s grid. Flakes from tools store grain centres beside their cell addresses because the parent can disappear. Pickup and splitting keep both in the fragment’s local frame. The recipe library remains independent. Reload into a fresh world before replacing the active one. `field_run.rs` drives ordinary acquisition and fitting with staged camera moves. `exhibit.rs` provides reproducible viewpoints. The [contact film](Trials/Contact/README.md#reproduction) shows the last few strokes on the pine by the outcrop. The earlier cuts run through the same player actions before filming starts. `impact_study.rs` and `exhibit.rs` select the specimen and camera positions. The [ground map](Output/Field/Ground.html) repeats the wide shot at 60 Hz using [measure.rs](Trials/Contact/measure.rs). Its colours show the average height change of each affected column. Total soil movement counts each transfer. The separate 120 Hz landing test advances soil at a different cadence and has its own deterministic replay.

## Rendering choices

In play, MetalKit sizes its drawable to the window's backing pixels. Each frame takes its actual presentation size from the acquired texture. `display.rs` separates that size from the world rendering scale and interface zoom. The camera follows the output aspect ratio. `Renderer::configure` builds replacement render targets before releasing the previous set, keeps scene geometry resident and resets temporal history when the resolution or AA mode changes. Native 4× MSAA and unfiltered native output composite directly into the drawable. Captures keep their requested dimensions.

[observe.rs](Game/observe.rs) accepts individual read-only inspection requests over a per-process Unix socket only while the View menu switch is enabled. A screenshot copies the final rendered texture and captures the matching diagnostic state in the same frame. PNG encoding and socket I/O run outside the game loop. The [command-line client](Scripts/hewn-inspect) chooses the output path locally.

The interface is drawn after the world resolve. `Viewport` maps design coordinates to physical pixels and reverses the transform for AppKit events. `label_cache.rs` shapes text with Core Text and caches grayscale coverage at its final size. Each line starts on a pixel boundary. `inspection.rs` packs the visible inventory and workbench views into a multisampled sheet, preserving the geometry of the selected pieces. Zoom changes refresh drawing and pointer mapping together. World scale changes leave these views intact. Run `make test-display` on a Mac with a Metal device to exercise all AA modes and compare the [workshop pixels across resolutions](Trials/Display/README.md).

Use the split sunlight maps for play. In the [direct sunlight trial](Trials/RayTracing/README.md) on M1 Pro, the 800 × 450 walk measured 4.57 ms at the GPU 95th percentile for split raster shadows and 23.58 ms for tiled rays. The ray experiment used an earlier renderer and remains useful for diagnosing contact shadows.

Ultra combines doubled dimensions with four-sample coverage on the main pass. Across the [48-frame comparison](Trials/AA/errors.csv), edge luminance error fell from 17.977 without AA to 7.033. Inspect motion as well as stills. Use O to compare the cheaper modes. Keep [live walking measurements](Trials/Performance/v9-lod-walk.csv) separate from [offscreen recording](Trials/Performance/CutThrough-capture.txt) and [CPU benchmarks](Trials/Performance/world9-bench.txt).

## Start with a place

The first thing we want to discover is whether someone would stop walking just to
look around. The second is whether they would look down, dig into the ground and
recognise what they just disturbed.

Build one short walk. Frame a distant landmark through something close, give the
player a reason to turn a corner, then let them reach the ground that caught their
eye. Spend detail where they slow down. Look back from the destination too.

Beauty has to survive movement, a change in viewing distance and the first shovel
stroke. Those are useful tests for every architectural choice below.

## Native engine

Target Apple Silicon with Rust and Metal. The shaders are Metal Shading Language. Keep the platform layer narrow so other backends can follow. Blender is optional for offline modelling, material studies and export experiments.

Measure frame time at a fixed drawable resolution along a repeatable walk and
during digging. Track CPU simulation and submission, GPU execution, memory and
slow frames. CPU and GPU work can overlap. Report wall-clock frame time separately.
Keep image readback off the normal frame path. Compare captures and timings before
accepting an optimization that changes the image.

## Engine and game

`Engine/` is a separate crate that knows nothing about Hewn. It holds the maths, contact, materials, scheduling and Metal layer, and the parts that explosives need: [shell.rs](Engine/shell.rs) bends and tears sheet metal with cells that divide where the load needs it, [blast.rs](Engine/blast.rs) turns a charge into pressure and casing speed, [ballistics.rs](Engine/ballistics.rs) flies fragments in order of contact, and [medium.rs](Engine/medium.rs) describes gravity and air at a point. [slicing.rs](Engine/slicing.rs) and [opening.rs](Engine/opening.rs) cut meshes and open skins. `Game/` holds everything that makes it Hewn and may import the engine. The engine never imports the game.

[ordnance.rs](Game/ordnance.rs) connects the two for rockets, grenades, steel plates and fragments in any landscape. [breach.rs](Game/breach.rs) only stages the Hull Breach practice. `Tests/breach.rs` runs the same scene without a window.

## What owns what?

Start in one application. These are responsibilities we can separate as needed.

| Responsibility | What it owns | What we can change |
| --- | --- | --- |
| Place | Landforms, paths, landmarks, planting and initial material distribution | Hand placement, rules, generation or a mix |
| Matter | What is where, how it moves, what is joined and what has changed | Representation, solver, active regions |
| Appearance | Surfaces, light, atmosphere, wind and distant detail | Engine, shaders, art style and level of detail |
| Interaction | Reach, grip, tool motion and the constraints on each action | Mouse, controller, replay or agent input |
| Observation | Saved views, measurements, captures and repeatable trials | Debug overlays, scripts and test harnesses |

An authored landscape can supply the initial conditions. Once the player edits a
patch, preserve that state. Reloading the patch or changing the view must not
restore a missing leaf, regrow a severed stem or fill in a hole.

## A landscape that makes sense

Compose the big shapes by hand first. Let local rules carry the idea into the
details. On a river bend, for example, a high-water mark might tie together a
change in stone colour, a line of driftwood and the lower limit of the grass.
Leave bare stretches between clusters. A player should be able to guess where
the ground is damp before touching it.

Try sharing a few inputs between appearance and behaviour. Moisture might affect
colour, roughness and cohesion. A wood fibre direction can guide both the grain
on a cut face and the direction of a split. Keep artistic controls over palette,
light and composition. Test whether the visual cues still tell the truth.

## The first shovel stroke

1. Capture the player's intended handle motion. Limit reach and force. Let contact
   with the ground influence the actual blade path.
2. In the worked area, move material according to blade contact, gravity and the
   material's response. Track mass in the bed, on the blade, in flight and at rest.
   Include anything that crosses the test boundary.
3. Update the visible surface, its collision shape and anything resting on it
   from the changed state. Newly exposed material belongs to the bank. Loose
   material belongs wherever it settles.
4. Walk away and come back. Dig into the new pile. Compare mass before and after,
   and inspect the silhouette, contact shadows and exposed layers at eye level.

A follow-up experiment should compare columns with a locally volumetric bank where a blade can undercut its support. Track the material moved from each representation and verify that the interface preserves contact and mass.

## Surfaces and interiors

The renderer can smooth a silhouette, add fine texture or simplify distant forms.
Players should still see the lip that stops the blade and the hollow that catches
the sand. Test grazing angles, moving shadows and the join between edited and
untouched ground. Watch for texture sliding as matter moves.

A surface shader can hide the intended
cell geometry. Keep a way to compare the finished image with the geometry and
contact data underneath. Compare fractures against the actual Voronoi faces.
Choose how wood, sand and stone look independently. A cosmetic seam
should never be the only evidence that a fracture happened.

### Looking inside

[slicing.rs](Engine/slicing.rs) cuts any closed mesh in two along a plane. The cut face ends on the outline of the skin edge for edge, so both halves are closed again, a pipe stays hollow and the volumes add up. The face asks the thing what it is made of at each point. [insides.rs](Game/insides.rs) answers for wood, stone, ore, iron, slag, charcoal and fibre from the same cells and grain that decide how they break. `Artifact::slice` opens a tool with all its parts and `Flesh` in [limb.rs](Game/limb.rs) opens the arm. A knapper's blow, a saw and a cutaway view share this one operation. The look inside changes nothing in the world.

[opening.rs](Engine/opening.rs) opens a closed skin from the other side. Given the places where matter is gone, it builds the closed wall of the hole and cuts skin and wall where they go through each other. [crossing.rs](Engine/crossing.rs) decides every crossing with whole numbers, so the two always meet edge for edge. Each new point remembers the points of the skin that it came from, so whatever bends the skin can bend the hole.

[open_body.rs](Game/open_body.rs) opens people with both. A wound that takes cells at the skin tears the skin of its owner, in the resting model, and shows fat, muscle, vessel and bone down to where it ends. The torn skin has the same bones and weights as any other and bends on the GPU. It is made beside the frame, once for each set of lost cells, and everyone without wounds shares one skin. `World::look` opens a person along its plane. The skin is posed and cut, and every point of the cut face is led back to its place in the resting model, where the plan of the body says what is there. Bone moves with its own section and flesh follows the skin and the bone near it. The mouth and the sockets of the eyes are pockets of skin around things that the plan holds, so the picture closes them at the rim first. Cloth and falling blood end at the plane too.

Arrows, blades, fragments, blood, dressings and the parts of machines find each section where its flesh is drawn, through `Human::carried`. The stance and the falling body keep `Human::pose`.

A look has a place and a reach. [opened.rs](Game/opened.rs) opens the scenery within it: trees standing or down, rock, houses, and what lies on the ground or hangs on a wall. Whole solids leave the picture and their halves behind the plane take their place, until the look ends. What falls, flies or hangs on a hook is cut in its own frame, so its inside goes with it. Arrows and what a hand holds stay whole, so one can see how they lie in what was opened. Machines and steel plates open the same way, with their own insides. `--open 0.3` lays the plane 0.3 m behind the surface of whatever stands in the middle of a shot, a person too.

`./build/hewn --shot slice --time 0.9 --png build/slice.png` shows someone opened from head to hip. Earlier in the same shot the plane opens a pipe, a log, a boulder, an axe and a cut arm, and then sweeps through the person from the side. `--shot injury` follows two arrows from a bow into a thigh. The first leaves a furrow in the skin, the second stops at the bone, and the plane then opens the thigh along its track.

## Working at human scale

Treat a connected branch as something a player can lift in one grip. A cut may
leave two independently movable objects. Preserve their shapes, composition and
history. A player can measure one, trim it, fit it into a socket and test the
joint. This is our first answer to what makes something a component.

Give the player leverage through tools, guides, clamps and repeated motions.
Preview a length where a saw meets timber. Let an agent query that same
measurement and move the same tool through the same limits. Keep privileged
inspection separate from play. A recorded input trace can exercise both paths.

For shared play, start by identifying who owns each edit and which state another
observer needs to see. Revisit synchronization when two actors can affect the
same load. Keep networking open. Test equivalent continuations in the local engine before relying on replay across machines.

## How we decide

Keep the camera route, scene seed or authored layout, lighting settings and tool
gesture with each promising trial. Compare stills and motion on the target Mac.
Measure live frame time separately from offline capture. When a choice proves
useful, record the evidence, its cost and what would make us revisit it.

Language, art direction, terrain representation and simulation resolution
are open. A prototype earns its place by producing a view or interaction worth
keeping. Its implementation can be replaced.


## Shared survival worlds

The host owns one `World`. `party.rs` temporarily lends the acting player's equipment, body and construction cursor to existing gameplay code, then restores the host. Terrain, launched objects, soil in flight, timber, buildings and physical inventory transfers remain shared. Each 120 Hz simulation tick advances every present body. A guest in disconnect grace still participates in contact. Archived guests start disconnected. The archive checks unique article ownership, including attached treatments and guest packs, and counts each spade load in the soil balance.

`multiplayer.rs` handles a private Unix socket and an optional QUIC endpoint on separate runtimes. Only a local agent can request structured observations. A random per-session invite supplies the server certificate and bearer secret. Bonjour advertises the address without these credentials. A connection generation prevents a stale disconnect from taking over a replacement connection. The host validates commands and applies them in arrival order. Each network round trip delivers an input batch and receives a JPEG. A reusable offscreen Metal renderer draws guest views separately from the host's display. There is no client-side prediction or replicated world simulation. Frame capture, encoding and transport latency limit the practical guest frame rate.

`guest.rs` maps keyboard, mouse and structured operations to survival actions. `control.rs` exposes the player's own body, inventory, interface, visible targets and chat. `aid.rs` attaches a real inventory article to a moving body section, changes flow at covered openings, and credits recovery only on simulated time. Severe injuries remain part of the same tissue model.

Run `make test ONLY=multiplayer` for gameplay checks. `HEWN_LOOPBACK=1 cargo test --profile checked --test multiplayer` adds a local QUIC round trip. On a Mac with Metal and local socket access, `cargo test --profile checked --lib live_agent -- --ignored --nocapture` drives the CLI and guest frame path.
