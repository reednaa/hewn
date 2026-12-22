# A larger procedural world

*Design notes for the next landscape experiment. The [current game](README.md)
still has three separate landscapes.*

**If I can see a tree on the skyline, I want to walk to it, cut a branch from
it and recognise the gap on my way home.**

Start with **one watershed, roughly a kilometre across**. Stand in the
[cove](Output/Field/Meadow.png), follow the [river](Output/Field/Amber.png)
to its source at the [tarn](Output/Field/Dusk.png), then come back over the
ridge. Use the three studies for their qualities of light, enclosure and
distance. Let each seed invent the actual geography.

## A walk worth taking

![Plan of a coastal valley. A stream descends from the high tarn through a ford and meadow to the cove. Two walks meet at the lake and the shore.](Trials/Landscape/Valley.svg)

*Concept map for one valley. The lines mark suggested walks. The first
path here will be the one someone wears into the grass.*

The loop measures about 2.6 km on the plan. At the [current walking
speed](Engine/Walker.hpp) that's about 18 minutes without stops, detours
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
5. **Find places to start.** Search the resulting land for a safe foothold,
   a legible landmark and reachable materials. Test actual sight lines, slope,
   wading depth, hand reach, carried weight and the fit of real specimens.
   If a site fails, try another site. Leave the ground and the player's empty
   pockets alone.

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
cord and bind an axe? Run the [actual workshop](Engine/Inventory.hpp) on the
specimens. A resource count can pass even when every branch is too short.
Allow a second attempt within a reasonable walk if the first edge breaks.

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

Today's [ground bed](Engine/Tessellation.hpp) covers 50 × 40 metres.
[Walking](Engine/World.hpp) is bounded inside it, the [skyline](Engine/Backdrop.hpp)
is separate scenery and [water](Shaders/World.metal) uses a common level.
At the current ground density, a square kilometre would require **256 million
columns** before adding a single tree. Generate a coarse plan for the whole
valley. Divide the detailed ground into pages the engine can load and release
independently. Visibility determines what we draw. Motion and load determine
where we resolve the physics.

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
  the original generation rules available for existing worlds. Preserve today's
  [version 12 landscapes](Engine/Archive.hpp) separately during the experiment.
- **Time away.** Let stable objects sleep. Finish an ongoing collapse. Later,
  running machines and changing water levels need their own active regions,
  even with no player nearby. Never award production just for elapsed time.

## What to prototype first

1. **One bend.** Cross the edge of today's ground on foot. Dig across the join,
   topple a tree over it, throw a stone beyond sight and return from the far
   side. Compare material totals, contact and object identities with an
   uninterrupted run. Repeat with a save mid-fall and reversed loading order.
2. **One walk.** Connect a cove, elevated lake and pass. First give the river
   a continuous downhill surface and shared depth queries. A changing flow
   around a dam needs a separate water simulation. Test a few hundred metres
   of travel before extending the walk to the full basin.
3. **Many starts.** Run 100 fixed seeds through a walking agent with ordinary
   gathering and workshop controls. Disable the [staged camera moves](Engine/FieldRun.hpp).
   Record time to first axe, failed attempts, viable house sites and loaded
   return trips. Keep failed seeds. Review the dullest walks alongside the best.

Film both directions at eye level, including an unplanned turn and the return
after cutting the skyline pine. Compare the [current 1440p walk](Trials/Display/README.md)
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
