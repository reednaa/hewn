# Two hours to find a beautiful world

Give this file to the exploring model along with [Design](DESIGN.md) and
[Architecture](ARCHITECTURE.md). Start the clock when the run starts. Work
autonomously for up to two hours. Leave time to verify and hand over the result.

**Make a place I want to stay in.** Give me a short first-person walk, a view I
remember and a patch of ground I want to touch. Spend the largest share of the
time looking at the actual result and improving it. You can surprise me.

## Native runtime

Use our own native engine. Start with Metal on Apple Silicon. Blender can supply
assets and visual studies. Budget for a live view early, even if the first scene
is only sky and terrain. Check GPU access immediately. On this Mac sandboxed
processes may see no GPU. Use the approved native execution path for GPU tests.
Runtime shader compilation works without the offline Metal compiler.

Compare live frame times at the same render resolution, with capture turned off.
Record CPU and GPU timings and stutters on the walk. Identify the expensive
parts of the best-looking scene before simplifying them.

## Look first

- Follow a path through alternating warm and cool tree silhouettes. Watch where
  poured soil lands and how much attention the ground gets.
- Try pale foreground rock, dark vegetation, clear shallows and distant islands.
  Which shapes still read while turning?
- Check surface detail against the physical shape when the camera gets close.

Borrow observations freely. Invent the place. None of these sets a required style.

## Suggested rhythm

| Elapsed | Work | Evidence to keep |
| --- | --- | --- |
| 0–10 min | Choose the fastest working route to a rendered view. Test movement and capture immediately. | One frame from the running scene |
| 10–40 min | Try two or three distinct compositions. Change the land, lighting, palette or vegetation pattern substantially. | A wide shot and ground view of each |
| 40–55 min | Walk each promising scene. Compare the reveals, the reverse view and the view straight down. Choose one and explain why. | Comparison sheet and a saved fallback |
| 55–95 min | Refine the winner. Alternate edits with fresh captures. Fix the most distracting thing in each pass. | Before and after from matching views |
| 95–110 min | Try a shovel stroke or a small persistent edit. Revisit the ground in motion. If time is tight, preserve the walk and document the missing interaction. | Short clip, with any mock-up identified |
| 110–120 min | Relaunch from the documented command, check the captures and write the handover. | A verified way to see the result |

Shift the time boxes as evidence warrants. If a tool stalls, use the fastest
working fallback. If only offline rendering works, deliver a camera walk and
explain what prevented live play. Keep a working version before risky changes.

## Possible departures

- **Chalk cove.** Descend through wind-bent pines. A sliver of turquoise widens
  into a bay. At the waterline, wet pebbles give way to pale sand.
- **Autumn ford.** Follow deep blue shade toward a copper canopy. A shaft of
  light catches suspended silt where a path disappears under shallow water.
- **Rain garden.** After a shower, follow water down a mossy rock face to a
  quiet pool. Test whether a restrained palette and intimate scale can beat a vista.

Invent other directions if they make stronger pictures. For each trial, decide
what the eye should find first, what it finds next and where it can rest.

## Review the work yourself

Look at the real frames after each meaningful change. At thumbnail size, can you
read the land and the focal point? At full size, do roots meet soil, rocks feel
heavy and shadows touch their objects? While walking, check for shimmer, popping,
repeated props, swimming textures and distracting camera movement. Turn away
from the best angle. Does the world still hold together?

Compare at the same output resolution. Keep gameplay captures free of diagnostic
overlays. Record live performance with resolution and hardware when measurable.
Label offline renders, concept images and staged effects clearly.

## Leave behind

Keep editable sources, a launch command and controls, a comparison sheet, the
best short walk and a concise report. Include external asset origins and licences,
what you tried, what you rejected, what actually responds to the player and the
one experiment you would run next. Keep these outputs together in the workspace.

Use available local tools and assets cleared for the project. No purchases or
publishing. The two hours are for exploring the world. A production engine
decision, a complete solver and a large procedural map can all wait.
