# A larger procedural world

A new survival world is **one watershed, a kilometre across**, with rivers, lakes and ten
biomes. [Play it](../README.md),
[compare twenty starts](Images/Valley/Starts.png) or [inspect the tests](../Trials/Landscape/README.md).
The three earlier landscapes remain accessible in Game.

![A generated river valley seen from the starting bank](Images/Valley/River.png)

## Biomes

| Biome | Where |
| --- | --- |
| Oak and hazel wood | Deep loam on low slopes |
| Birch wood | Thin or disturbed soil |
| Pine forest | Dry sand and ridges |
| Fir slope | High or shaded ground |
| Willow carr | Wet banks |
| Reed marsh | Lake edges and slow water |
| Flood meadow | Flat ground by the river |
| Heath | Poor, exposed ground |
| Crag and scree | Steep or high ground |
| Shore | Coast |

Each biome splits into stands with one leading species and one age. Nature takes back
footprints, chips and unprotected holes. A hole lasts if boards, stones or a roof protect it.

Trees drop litter: about 3 cm under oaks and pines, 4 cm under firs and 2 cm under
birches. It is soft underfoot, can be dug, and returns after it is cleared. Cut hazel
and willow send up new shoots from the stump. Moss and shelf fungi mark wood that has
rotted soft.

## The first playable region

Each seed chooses a terrain family, broad relief, climate, channel path,
strata, vegetation and loose specimens. The six families include dry heath,
islands, steep highlands, an estuary, a broad reach and a basin with an
upper pool. A family guides the shape. No landmark or resource is promised.

Start with empty hands. Search outwards from the origin until a ring
contains a dry foothold with headroom and a walkable exit. Face the most
open view on that ring. Never change a seed's trees or loose materials to
ease the first day. Seed 7 is a useful reproducible first axe route.

Follow a current. Cut a bank, sink posts and tie a crooked branch between
them. The openings depend on the actual fitted shapes. The water has to
go somewhere, and a support can fail before the water reaches the top.
Shallow water slows movement. Deeper currents push a swimmer downstream.
The [architecture](../ARCHITECTURE.md) describes the resolution and limits.

## The longer view

**If I can see a tree on the skyline, I want to walk to it, cut a branch from
it and recognise the gap on my way home.**

That is what one watershed should allow. Stand in the
[cove](../Output/Field/Meadow.png), follow the [river](../Output/Field/Amber.png)
to its source at the [tarn](../Output/Field/Dusk.png), then come back over the
ridge. Use the three studies for their qualities of light, enclosure and
distance. Let each seed invent the actual geography.

## A walk worth taking

![Plan of a coastal valley. A stream descends from the high tarn through a ford and meadow to the cove. Two walks meet at the lake and the shore.](../Trials/Landscape/Valley.svg)

*Concept map for one valley. The lines mark suggested walks. The first
path here will be the one someone wears into the grass.*

The loop measures about 2.6 km on the plan. At the [current walking
speed](../Game/walker.rs) that's about 18 minutes without stops, detours
or a load. Keep the first useful discoveries close to the shore. A trip
to the lake should be a choice on the first day.

| Place | What draws you there | What you learn by stopping |
| --- | --- | --- |
| Cove | Two dark pines frame a pale sea arch. Turn inland and the fork in the ridge echoes its shape. | Driftwood collects beyond the wet sand. A straight fallen limb is worth picking up on the way out. |
| Low meadow | A bright strip of grass opens between the trees. The river is audible before it appears. | Long fibres grow at the damp margin. Old debris caught above today's waterline makes this tempting flat ground a risky home. |
| Ford | Pale gravel shows through shallow water. A dark stripe cuts across the exposed bank opposite. | Try the loose stones here. Follow the stripe uphill to find the parent rock. A bridge could keep the route open in flood. |
| High tarn | The gorge hides the lake until the last bend. Then the canopy gives way to still water and a wide sky. | Find where the water spills over a stone lip. Look back down the valley and pick out the sea through the notch. |
| Saddle | Wind opens a gap in the trees. A lone, forked pine breaks the outline of the ridge. | The exposed return is easy to follow. The longer way around the steep face may be quicker with a heavy pole. |
| Upper terrace | The sea arch comes back into view below a stand of sheltered timber. | Dry ground, good supports and a long carry for water. From here you can see the other site in the meadow. |

Give the player **a reason to learn both ways home**. The first time up, the
stream tells you where to go. On the way back, the ridge tells you where you
have been. Later, a crossing you built or a slope you cleared might change
which way you go. A good test is whether someone can give a friend directions
without opening a map.

## What a seed decides

1. **Shape the horizon.** Sketch a coast, high ground, passes and rock layers
   across the whole drainage basin. Vary the direction, width and spacing of
   ridges. Leave room for a broad quiet shape beside a busy one. Plan the
   entire river from its source, even when only the mouth is in view.
2. **Give water a way out.** Route runoff over that broad relief. Combine
   tributaries, retain chosen depressions as lakes and find their spill points.
   Carve channels, spread sediment where the grade eases and check drainage
   again after adding local detail. Share the same bank heights, bed and water
   level between the view, wet ground and crossing tests.
3. **Expose what is underneath.** Run a rock layer through a hillside. Let a
   cliff reveal it, a gully carry fragments down and the river sort them.
   A player who finds one good stone should have a useful theory about where
   to find another. The same rule can lead to clay workings and eventually
   ore transport.
4. **Grow communities of plants.** Use soil depth, wetness, sun, exposure and
   shelter to place groves. Let each canopy change the light and litter below
   it. Give neighbouring trees shared growing conditions and individual grain,
   lean and forks. Reserve open ground for reasons the player can see, such as
   flood scour, thin soil or a recent windfall.
5. **Find places to start.** Test actual sight lines, slope, clearance and
   wading depth. If a foothold is unsafe, try the next. Keep starter difficulty
   independent of that safety check. Record how far people travel to collect
   workable specimens and how much they can carry on the way back.

Use one sun, weather system and time of day across the walk. Get the cool
gorge, amber clearing and silver lake from orientation, species, shade and
reflected sky. Let colour change with the hour. At walking speed alternate
enclosure with a reveal. Keep stretches of bare gravel, calm water and deep
shade where the eye can rest.

**Vary the journey as well as the view.** Try a second seed with two short
streams separated by a steep spur. The best timber and stone lie in different
valleys. Try a third with a long shallow inlet where the opposite bank looks
close but the first ford is far upstream. A bridge has a different value in
each. The arch, the lake and even the loop above are optional. Judge the
generator by the routes people actually choose.

## What the player changes

Start with a practical question. Can an empty-handed player find loose
knappable stone, a hammerstone, a suitable branch and enough fibre to twist
cord and bind an axe? Run the [actual workshop](../Game/inventory.rs) on the
specimens. A resource count can pass even when every branch is too short.
Measure the cost of a second attempt if the first edge breaks.

Then follow one crooked pine beside the ford. Judge whether its trunk will
reach the far bank and which way it will fall. Its crown might catch on
the opposite bank while the trunk falls short. If it spans the stream,
trim a fork to seat it on rock and leave the offcut in the shallows. Carry
another branch up to the terrace and fit it into a roof. Walk out of sight,
save, return and take the roof apart. The stump, bearing cut, offcut and
recovered branch must all agree. Removing a support should still put the
same load back in motion.

That crossing is the beginning of a settlement. Hauling wears a track to
the bank. A shed saves carrying tools. A longer span might take a loaded cart.
Much later a machine might use the same route. Generate the reasons to build.
Leave the buildings, roads and industry to the people who settle here.

## How the world stays affordable

A square kilometre holds **256 million soil columns**. The [generated bed](../Game/bed.rs)
only creates the ones that somebody touches.
The generator samples untouched sites directly. [Draw pages](../Game/valley_draw.rs)
can come and go while the objects in the valley keep their identities.
Land grows in [plots](../Game/plots.rs) around the people in it, and untouched plants
far from everybody give up their wood again. Activated soil and objects stay resident.

| Scope | Keep available | When it changes |
| --- | --- | --- |
| Whole watershed | Seed, generator revision, ridges, drainage, strata, stands and a coarse view of lasting edits | Rebuild affected distant silhouettes when a grove is cut, a bank moves or a roof goes up. |
| Approaching ground | Terrain, water surfaces, individual trunks, exposed stone and saved changes along likely paths | Prepare ahead of motion in the background. Match boundaries and silhouettes to the existing view. |
| Active contact | Actual Voronoi sites, bonds, supports and material history wherever forces can propagate | Wake ahead of a flying arrow, swinging blade, falling crown or moving load, even behind the player. |
| Resting matter | Reproducible untouched matter plus exact changes, ownership and support dependencies | Release detailed memory once stable and saved. Wake the connected parts if a support changes. |

- **Stable addresses.** Use signed world coordinates for places and local
  coordinates for fine contact. Assign each candidate tree an identity from
  the world seed, source location, species and local index before testing
  whether it has space to grow. Resolve competition in a fixed order, even
  across pages. Adding flowers must never renumber the pines. Keep the
  source identity through cutting, carrying and joining.
- **One owner across a boundary.** Adjacent pages sample the same neighbouring
  sites and share the same Voronoi faces. A page seam has no fixed rim.
  A tree can occupy several pages with one set of bonds. If two players
  approach it from different valleys, they see and cut the same tree. Keep
  every affected page active until contact and load transfer finish. If the
  destination is late, wait for it before advancing the interaction.
- **Save the consequences together.** Record the missing branch at its source
  and its new owner in the same recoverable save. Include changes to soil,
  loose fragments, tools, structures, pack layout and in-progress work. Keep
  the original generation rules available for existing worlds. Preserve
  [classic saves](../Game/archive.rs) separately.
- **Time away.** Let stable objects sleep. Finish an ongoing collapse. Later,
  running machines and changing water levels need their own active regions,
  even with no player nearby. Never award production just for elapsed time.

## Before expanding the playable region

1. **One bend.** Cross the edge of today's ground on foot. Dig across the join,
   topple a tree over it, throw a stone beyond sight and return from the far
   side. Compare material totals, contact and object identities with an
   uninterrupted run. Repeat with a save mid-fall and reversed loading order.
2. **One walk.** Connect a cove, elevated lake and pass. Change the flow
   around a dam from both banks. Return from the ridge and check how the
   valley floor has changed.
3. **Many starts.** Run 100 fixed seeds through a walking agent with ordinary
   gathering and workshop controls. Disable the [staged camera moves](../Game/field_run.rs).
   Record time to first axe, failed attempts, viable house sites and loaded
   return trips. Keep failed seeds. Review the dullest walks alongside the best.

Film both directions at eye level, including an unplanned turn and the return
after cutting the skyline pine. Compare the [current 1440p walk](../Trials/Display/README.md)
on the same Mac at native resolution and 4× MSAA. Aim for 60 fps. Track slow
frames, streaming waits, peak memory and save growth over repeated laps.
Increase the region only once travel feels continuous, memory levels off and
the player can recognise what they changed from across the valley.

## Over the next pass

Add a neighbouring basin that shares the ridge, rock layers and weather.
Let one side catch the rain while the other stays dry. Give the player a
reason to cross, such as finding long straight timber on the sheltered side,
and a reason to come back, such as a workshop beside reliable water. See
whether people improve the pass, travel around the headland or move house.
That decision tells us more about the value of a larger world than its area.
