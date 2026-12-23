# Design

## First principle — physical bonds and object identity

**The smallest voxel is a material atom.** Every physical interaction ultimately
happens between atoms. An object holds together because its atoms are bonded.
Its strength, shape and motion come from those bonds, the material and the
loads they carry. This is the foundation of the game.

**Voronoi cells are the default.** Each point belongs to its nearest material
site. A shared face is a place where neighbouring atoms can exchange force,
carry stress or separate. Place sites along fibres in a blade of grass,
across a leaf and through the grain of timber. Give the same attention to
the ground, the edge of a tool and the pieces that fly off it. A site keeps
its identity when it moves, bends, breaks free or changes hands.

An axe must touch the wood with its actual cutting edge. The moving edge acts
on the atoms in its path. The visible notch, chips and sawdust are the wood
that lost its connections. The crown puts the surviving fibres under load.
Cutting a different side, striking higher up, or leaving a narrow strip of
intact grain changes what happens next. If the remaining bonds can support
the tree it stays up, however many times it has been struck. When they fail,
gravity, momentum, the stump, the branches and the terrain determine its fall.

**Both sides of a contact matter.** An axe can bite stone and lose part of
its cutting edge. The next swing has to make do with the flint still attached.
A pick point can split a branch. A hurled stone can chip the rock it hits and
fracture itself. The tool's name never decides what it is allowed to hit.

Use the same rule on a house. The post carries its old cuts and crooked grain
into the wall. Cut through a loaded section and the weight shifts to the
remaining joints. A roof can sag, hold or come down. Each pole, lashing and
piece of brush has a place to go when support gives way.

Follow the fall all the way to the ground. Leaves catch air, fold and slide
against stone, and pull on their attachments. An overloaded stalk tears at
its bonds and the leaves themselves settle as litter. The branch beneath
them may split on a sharp rock or press a rut into wet earth. Displaced
soil has to go somewhere. A later shovel stroke must find it there.
Grass bends under the load, springs back where it can, and stays crushed
or severed where its fibres fail.

Follow one blade of grass. A boot can press it flat, an edge can pass above
it, and a second pass can take the tip after the blade springs back. The
bent stump and the clipping together account for the original blade. If it
bore a flower, the flower goes with the stem that still holds it. A loose
cutting can catch the wind, catch on a stone or be cut again. The same
principle applies to a torn leaf and a branch woven into a roof.

The same rule governs a bow limb, a lashing, the roof above a player and the
ground supporting it. A simulation may solve a sleeping or rigidly moving
group together while the bonds permit it. A local interaction must resolve
the individual atoms and preserve their state when they separate or rejoin.
Rendering reads that physical state. A hit counter, a canned fall or a debris
effect can never decide the outcome.

**The world keeps the actual object through every change.** A tree that falls
is the same tree lying on the ground, with its crooked trunk, forks, branches,
bark and crown. Build with that tree and those features come along. If a branch
gets in the way, the player must find a use for it, leave room for it or cut
it off. The severed branch stays where it falls.

A branch chosen for a bow keeps its bend, thickness, grain, knots and condition.
They determine how it fits, how far it bends, how much energy it can store and
where it might break. Two branches can make very different bows. Show enough
of those differences for a player to make an informed choice.

- Moving, carrying, storing, equipping, placing and saving preserve the object's
  identity, geometry, material, state and history. This applies to **everything**.
- Every change of form needs a physical operation. A cut produces the actual
  separated parts and any waste. A joint keeps the particular objects it joins.
  Dismantling recovers those objects in their current condition.
- Inventory labels and counts summarize real objects. A recipe describes the
  work and the required properties. Neither can replace an object with a generic
  unit. A planned structure describes how to fit what the player has.
- An object keeps its identity until nature has physically taken it apart. Chips
  sink into the soil, wood rots and prints close, at rates set by moisture, shelter
  and the material. What they were made of goes into nature's account.
- A cheaper simulation or a distant view may hide detail. It must preserve
  enough information to restore the same object and its physical consequences.

Use this test for every new system. Follow one distinctive object from nature
into a tool or a building, through storage and a save, then back out again.
A player should be able to point to what became of it and explain each change.

*What we are building. For how and why, see [ARCHITECTURE.md](../ARCHITECTURE.md).*

## A recipe records work

A player should be able to invent a process by doing it, or sketch it at a
bench with stand-ins. Break a stone with a second stone. Try each piece against
a stick and turn the stick between passes. The useful discovery might be the
angle that produced an edge, the sequence of scrapes, or the whole process.
Keep the other pieces for later. A smaller stone is still stone.

A recipe describes what will fit and how to work it. Refer to a particular
earlier result when it matters. A player can change the grip or the angle,
substitute a local piece, inspect a partial cut and decide whether to continue.
An axe and a door both involve real pieces held together under load. The grip,
working surface, freedom of motion and supports determine what happens in use.

The personal library travels between landscapes. A shared design carries its
instructions, credit and any smaller recipes it uses. Someone else can build
a variation with local stock and share that variation in turn. The original
author keeps their work and their materials.

## Objective

A first-person survival game in a world beautiful enough to explore even when
you have nothing to build. Begin empty-handed with a hard first night ahead.
Learn to live off the land, shape materials, build a home and eventually create
machines capable of working alongside you.

The ground, tools, structures and player are all made of physical pieces.

[A body for the player](Body.md) follows an arrow through those pieces and
tests how the wound changes vision, grip and gait. It includes references for living
archers, zombies and spiders.

## The starting world

Begin in untouched nature. Mountains, water, soil, trees, plants and wildlife
make a place worth exploring before anyone arrives. There are no houses, roads,
ruins or existing industries to inherit. People build civilisation from what
they find.

Choose the nearest safe walkable land around the origin with a view of the
surroundings. Check headroom, dry footing and a way forward. Leave resources
where the landscape put them. A start can be isolated. It can take a real
journey to find the right stone, a long enough fibre or a suitable branch.

A player can set a piece down freely, seat it in the earth or bind it to
another piece. Shape, ground contact and the strength of the joint decide
what stays up. A gap in a wall lets water through. Pressure on its timbers
can break the weakest connection. A living river can change the value of
a crossing, a dry bank or a protected workshop.

A home is one of the first lasting changes a player can make. Choose a site,
prepare the ground, bring materials, make supports, span openings and put a roof
over a dry space. A lean-to can shelter one person while they work on a house.
The house can grow a room, a workshop or a storehouse. Each part can be changed,
repaired or taken down. The shape of the land and the materials nearby should
give settlements their own character.

As people settle, paths connect homes to water and food. Shared shelters, farms,
bridges, workshops, transport and power can grow into villages and cities. A
settlement's history should be visible in what people chose to build, move,
preserve and replace.

A later adventure mode could start with abandoned houses, cities and other
structures. Keep that initial condition separate from the survival world.

[A larger procedural world](World.md) explores how to grow a coastline, river
and high lake into one walkable landscape, and what should change between seeds.

## Principles

- **Beauty matters.** A distant view should draw you in. Up close, the ground should
  reward attention. A freshly dug bank should be as convincing as the untouched one.
- **Material properties decide behaviour.** Wood splits along its grain. Gold is denser
  than sand, so water moves it differently.
- **Matter is moldable.** You can dig it, pile it, stamp it, shape it and break it.
- **Pieces can be irregular.** The world should not look or feel like a grid of cubes.
- **Physics is the gameplay.** Results come from the simulation, not from scripted outcomes.
- **Agent native.** An AI agent can craft, build and playtest anything a human can.
- **Multiplayer.** Several people and agents share one world.

## Progression through capability

Start with decisions a person can make by looking around. Where is there fresh
water? What will keep me dry tonight? Can I carry what I need back up that slope?
Getting these decisions wrong should be costly. The world should give enough
warning to let a careful player learn.

The same basic actions carry through a long game.

- **Observe and measure.** Identify a useful material, its condition, how much
  there is and how far it has to travel.
- **Gather and move.** Separate matter from its surroundings, hold it, transport
  it and put it somewhere it will stay.
- **Shape and join.** Cut, crush, bend, bind, seal and fit parts together.
- **Store and convert.** Keep food, water, materials and energy available.
  Turn heat, motion and electricity into useful work.
- **Sense and control.** Detect a condition, choose an action, drive a tool and
  check the result. A person, a mechanical linkage or a robot can close this loop.
- **Maintain and recover.** Repair wear, replace failed parts, salvage material
  and restore the places people depend on.

Progress means gaining leverage over a real constraint. A handle lets you apply
more force. A cart lets you haul more in one trip. A workshop lets you make
parts that fit one another reliably. A powered machine can keep a process going
while you work elsewhere. Several routes to the same capability should be viable.

## From a first shelter to industry

Use these goals to test whether the primitives work together. The order can
depend on the landscape, the people present and the resources they find.

| Goal | A question the world should answer |
| --- | --- |
| Survive the first nights | Can I get water, warmth, food and shelter with what I can reach and carry? |
| Make a dependable home | Can I keep supplies safe, grow or gather food and repair my tools? |
| Build a workshop | Can I control heat, shape harder materials and reproduce a part that fits? |
| Mechanise work | Can I deliver power to a tool and move its inputs and outputs? |
| Run a factory | Can I sustain throughput when fuel, storage, transport or a worn bearing becomes the bottleneck? |
| Delegate work | Can I give a robot a task, let it observe the result and recover when conditions change? |

A mining robot is a useful test. It needs to reach the deposit, separate useful
material, handle waste, carry its load and return for power or repair. The hole
it leaves, the ore it brings back and the ground its wheels cross all belong to
the shared world. The player should be able to follow it and understand a failure.

Industrial activity should leave a readable history. A diverted stream can
change a meadow. A worked quarry can become a reservoir. Give players reasons
and means to care for the places that sustain them as their reach grows.

An industrial complex in space is one possible very late goal. What motivates
that journey, how it plays and whether it defines an ending are open questions.

## How materials emerge

We want a small set of fundamental substances. Familiar names such as gravel, mud and
steel describe what players get by working with those substances. The simulation derives
properties such as friction, cohesion and strength from three things.

- **Composition.** What substances are present, how much of each, and how they are mixed.
- **Structure.** Pore space, fibre direction and the bonds between pieces.
- **State and history.** Temperature, moisture and lasting changes from crushing, firing
  or working a metal.

These distinctions should let players discover processes we never wrote recipes for.

- **Stone.** Crush basalt or limestone into gravel, then sand, then silt. The fragments
  retain the properties of the rock they came from.
  We can decide later whether to model each rock type as a substance or a mix of minerals.
- **Dirt.** Mix mineral grains and organic matter. As water fills the pores, the same
  dirt can go from dry to damp to muddy. The proportions of sand, silt and clay minerals
  determine how much water it holds and how easily it flows.
- **Clay.** Clay minerals give wet
  clay its ability to hold a shape. Mold it into a brick and dry it, and water can soften
  it again. Fire it into ceramic and that change lasts, even if you crush the brick.
  The same process makes bowls and tiles.
- **Wood.** Fibre direction affects how a branch bends and where a log splits. Cutting
  and grinding the same wood gives us planks, splinters and sawdust.
- **Steel.** Coal can supply carbon. With enough heat and time, iron can take up carbon
  to form steel. Carbon content and the way the metal is heated and cooled affect how
  hard or brittle it becomes.

Two rules keep these interactions consistent.

- **Account for all matter.** Water absorbed by dirt must come from somewhere and go
  somewhere when it dries. Gold mixed with sand can be panned out. Carbon incorporated
  into steel stays in the fragments when it breaks.
- **Preserve material identity.** Changing simulation detail must never turn a pebble
  into sand. Crushing it can.

## Nature takes back what nobody protects

Every change is slowly absorbed by the land, by the same laws for everyone.

- **Holes fill by natural processes alone.** Bare walls creep and slump, soaked ones
  faster. Silt gathers in the hollow and turf closes over it.
- **Protection is physical, never a flag.** A wall touching the soil holds it. A roof
  keeps the rain out. A player who wants a permanent hole has to build one.
- **Better materials last.** Wet, contact with the soil, thickness, bark and species
  decide how fast wood weakens. The prompt on a member says how it is and why, while
  there is still time to act. Stone does not weaken.

## Moments we are designing for

- **Shovel:** you dig into sand and lift some of it. Tilt or jerk the shovel and it falls off.
- **Stamp:** you press an object into the ground and the imprint stays.
- **Gold panning:** you swirl dirt, sand and water in a pan. Lighter material washes over
  the rim, and the heavy gold stays at the bottom.
- **Building:** you shape and join strongly bound materials into tools and structures.

**Later**

- **Buggy:** you drive a vehicle whose spinning wheels dig ruts and throw up dirt.
- **Gun:** powder burns, gas drives the bullet out, and it hits a tree. Wood splinters, the
  bullet leaves a hole or lodges, and the tree shakes. The explosion itself is simulated.
- **Aircraft:** you build a plane, and it flies because of its shape, weight and the wind.
- **Pump:** you build a cylinder, piston and valves. Moving the piston changes the pressure
  inside, and that moves the water or air. A leaky pump works badly.
- **Bow:** you bend an elastic limb with a string. It stores your effort and gives it back to the
  arrow. Draw it too far and it snaps.
- **Engine:** fuel burns in a cylinder, the hot gas pushes a piston, and the piston turns a wheel.
- **Rocket:** fuel burns in a chamber, gas rushes out of a nozzle, and the rocket is pushed the
  other way.

## Long-term vision

Use the same physical foundations across these areas.

- **Air:** wind, sails, parachutes, gliders, planes, dust storms and dunes.
- **Pressure:** compressed air and water, pumps, pistons, valves, tanks, hoses and leaks.
- **Elasticity:** bows, strings, springs, ropes, catapults and suspension.
- **Combustion:** fuel, air and heat react to make fire, hot gas and force, from a campfire to
  a rocket engine.
- **Heat:** melting, casting metal, freezing, boiling and steam.
- **Force:** guns, cannons, mining charges, collapsing buildings and landslides.
- **Water:** rivers, erosion, boats, dams, floods and rain.
- **Machines:** gears, engines, mills, cranes and vehicles.
- **Living things:** growing plants, falling trees, and animals made of pieces.
- **Energy:** electricity, magnets, and sound that comes from what actually collided.

Start by tracing the consequences of a single cut, impact or shovel stroke from contact to rest.

## Design challenges

- How do pieces become a crafting component?
- How do players shape and assemble matter without handling every piece individually?
- How do agents craft, build and playtest as easily as humans?

The [architecture notes](../ARCHITECTURE.md) describe the current approach.

## Platforms

Apple Silicon first. Linux and Windows later.
