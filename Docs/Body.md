# A body for the player

*Play [The Living Body](#the-living-body) for the whole character, or use
[The Draw Hand](#first-native-trial) to compare six forearm shots. The encounters
with [other creatures](Creatures.md) are design proposals.*

**Can I still draw my bow?** An arrow grazes the arm that pulls the string.
There's blood on the sleeve, but the next shot feels right. Replay the shot
with the arm turned. This time two fingers slip off the string halfway through
the draw. The bow is fine. Put it down and the same hand has trouble holding
a heavy axe. You can still walk home, push a door open and pick up a light
stick with the other hand.

Try the [forearm study](../Trials/Body/Forearm.html) in a browser. Compare
**Tendon** and **Vessel** at the same draw, then advance time. Drag the arrow
to find the gap between them. Each change starts from an intact arm. The
cross-section and coefficients are fictional, in game units. This is a design
experiment separate from the native simulation.

[![The arrow crosses two tendon bundles and lodges in muscle. The draw hand loses its grip while the blood supply is still full.](Images/Body/Forearm.png)](../Trials/Body/Forearm.html)

## The Living Body

Run `make body` on a Mac or choose **Practice → The Living Body**. This starts
a separate cove with a bow and three arrows. In normal Survival, look down at
your own legs or press **Q** to inspect your character outside building mode.
Incoming test shots are confined to practice.

For the blood simulation, run `make blood`. The view starts with **Right thigh**
selected. Press **R** and watch blood leave the vessels around the puncture.
Press **Shift+M** to see the same shot in the ordinary view. Walk a few
steps to leave a trail. Compare the two loss counters with a fresh lung shot.

![The clothed archer, the live cross-section through the chest and the five measures of performance](Images/Body/Player.png)

| Control | What happens |
| --- | --- |
| **J / K** | Cycle 33 points on the body, including a forearm vein. The gold ring and the cross-section follow the chosen point. Left and right refer to the player. |
| **R** | Launch one of your arrows from the indicated side. The shot is aimed when fired. Moving can make it miss. |
| **Esc**, then **Shift+click** | Shoot through the point you click from the current viewing angle. Try a gap between an arm and the ribs. Click without Shift to capture the mouse again. |
| **M** | Take off the skin to show the muscles. Press again for bones, organs, vessels and nerves, and once more to return to the skin. |
| **Shift+M** | Show circulation through the arteries, tissue beds and veins. Press again to return to the skin. The simulation keeps running as you switch views. |
| **Q** | Switch between orbiting the body and first-person play. With the mouse captured, move it horizontally in inspection to rotate. Scroll to zoom toward the selected site. |
| **E** | Recover a lodged arrow in inspection. Tissue damage remains. |
| Hold left click | Try drawing the bow. Release to shoot or right-click to lower it. |
| **W A S D**, **Space** | Walk or jump. Compare the two legs after a knee hit. |
| **Shift+R** | Confirm a fresh trial. **F5** and **F9** save and restore this practice separately. |

![Anatomy view of the same player with the left lung selected](Images/Body/Anatomy.png)

Try three fresh starts. Hit the **left knee** and try running and jumping.
Hit the **right tendon** and attempt another draw. Then hit the **left lung**.
Wait a few seconds and compare breathing while standing still and walking.
Try an eye shot in first person to see the loss of peripheral vision on that side.

![An arrow lodged in the left knee reduces stride while both hands retain their grip](Images/Body/Knee.png)

**The skin.** Players and guests wear one of two bodies modelled in Blender.
Choose **View → Body → Man** or **Woman**. Each guest keeps one of the two.
Everyone is nude until there are clothes to make. The pictures on this
page still show the earlier painted outfit and the older insides. Edit the
bodies as described in [`Art/Body`](../Art/Body/README.md).

**What lies beneath it.** Each body is a solid of 2 mm cells
([`Game/body_plan.rs`](../Game/body_plan.rs)). Every cell belongs to one of about
1,700 named bones, muscles, tendons, vessels, nerves and organs, fitted to that
body from a medical atlas. The skin you see, what an arrow meets and what
**M** shows are the same body. [The credits](../CREDITS.md) list which parts are
our own approximations. Vessels and nerves thinner than a cell are missing.

**What a wound costs.** [Human](../Game/human.rs) counts how much of each
structure is cut through, and each motion asks for its own muscles, tendons,
nerves and bones:

| Cut | What it costs |
| --- | --- |
| Biceps | Pulling the string, lifting and dragging. The arm still pushes. |
| Triceps | Holding the bow away. The arm still pulls. |
| Radial nerve | Straightening the elbow and opening the hand |
| Median or ulnar nerve | Half of the grasp each |
| Shin bone or Achilles tendon | Pushing off, so pace, stride and jumps |
| Sciatic nerve | The knee's bend and the whole foot |
| Carotid artery or jugular vein | Fast loss of blood |

Swinging, throwing, digging, dragging timber, crafting, building, bandaging,
swimming and shooting all ask the same body. Someone who can hold nothing in
either hand drops what they drag and cannot pick anything up.

The body still moves as 17 sections that share the tissue around each joint, so
muscles do not bulge or slide. Older saves keep their wounds: each one moves to
the nearest tissue of the same kind.

### Following one shot

![Arterial flow and venous return with the right thigh selected](Images/Body/Blood.png)

[The circulation](../Game/circulation.rs) moves 7,507 equal-volume packets
through two pumping chambers, the lungs and 17 regions of the body. Pressure
differences drive flow. A wound drains the local supply, and vessel damage
restricts onward flow. The game uses a five-litre scale for the readout.
Red indicates arterial flow and violet indicates venous return. The bands
move with the volume transported. **Shift+M** shows rates for both sides.

[The renderer](../Game/human_voxels.rs) draws the body's own 2 mm cells.
The packet count determines fluid volume independently of the render grid.
[Metal](../Shaders/Human.metal) skips empty blocks and stops at the first visible
cell. People with matching body sections share those blocks. Movement updates
the pose of each section. Wounds change only the affected sections.

[The skin](../Game/skin.rs) is coloured raw and red where the arrow breaks it.
It pales as blood is lost. Blood in the wound travels with the moving
section until it reaches an opening. Slower drops run down the surface.
Faster drops inherit the section's velocity, fall under gravity and collect
where they strike the world. **Escaped** counts only cells that have reached
the exterior. **Internal loss** counts blood trapped inside the body. Both
come out of the same reserve.

![Blood runs down the leg and collects on the path after a thigh shot](Images/Body/Flow.png)

[Player physics](../Game/player_physics.rs) transfers the arrow's lost momentum
to the regions it crossed. An off-centre hit turns the struck section. The
joint motors support the player's pose while they can still stand. Loss of
motor control releases those motors. The rigid bodies fall under gravity,
with joint limits, self-contact and collisions against the terrain. Lodged
arrows, punctures and the blood inside the player follow the same frames.
**F5** and **F9** preserve the motion, the circulating supply, drops and pools.

![The player after a fall, with the shaft still attached to the chest](Images/Body/Collapse.png)

This is a gameplay model. Circulation uses regional pressure estimates,
limb contact uses simplified shapes and the joints have approximate limits.
Individual bone fragments, treatment, healing and NPC opponents remain
future work.

Run `make test ONLY=human` for [the body tests](../Tests/human.rs).
For reproducible Metal captures use `./build/hewn --shot anatomy --size 1440x900
--aa msaa --hud --png build/Anatomy.png`. Other captures use `body`, `bodyhit`
and `bodyview` for the clothed figure, knee shot and first-person view. Use
`blood` for the intact supply, `flow` and `bleeding` for the two views of the
same thigh shot, and `collapse` for the landing. Use `veins` for a close view of
the forearm or `crowd` to draw 25 people. The extra 24 are poses for the
rendering trial and have no NPC behaviour.

For design comparisons and anatomy sources, see the [reference notes](References.md).

## How it should feel

Show the chest, arms, hands, legs and feet when the player looks down. Use
one pose for the view, shadow, collision, clothing and equipment. Anchor the
camera near the eyes and damp the view separately. Let the hand that misses
its grip actually fall away from the handle.

The first warning should come from the action. A boot lands early. A tool
twists. The string stops short. On inspection, name the side and the practical
problem, for example **“Right hand slips under load.”** Let players distinguish
what they can see, what they can feel and what remains uncertain. Reserve the
precise internal view for practice and debugging.

| What changed | What the player notices | What still works |
| --- | --- | --- |
| Skin and fat parted, deeper fibres intact | A shallow opening with blood at its rim | Full grip and stride |
| A few muscle bundles tore | Less force in the direction those fibres pull | Lighter loads and supported movements |
| A tendon or nerve path failed | Particular fingers stop pulling, or the wrist fails to hold its angle | Other fingers and the opposite hand keep their own control |
| A leg bone lost support under load | A short step on that side, then a buckle if the next step asks too much | Shed the log, lean on a staff or crawl if the arms can carry the load |
| One eye lost its signal | Sight shifts to the working eye. The old bow alignment is off. | Reposition the bow and sight along it again. Keep the horizon stable and the central view clear. |
| One lung lost function | Hard work draws down breath faster | Rest, walk slowly or carry less |
| A vessel opened | Drops mark the route. Grip may be fine initially, then effort becomes harder throughout the body. | A binding can slow an accessible leak. A broken support still needs bracing. |

## From the point to the next step

1. **Pose the actual parts.** Start with articulated bones and joint limits.
   Trace muscle fibres into tendons across joints. Place organs inside the
   skeleton, each eye in its socket, and route controls through the spine
   and peripheral nerves. Give every structure a stable local identity.
2. **Find the first contact.** Sweep the moving point against the previous
   and current poses, including clothing, carried gear and cover. A coarse
   limb bound can reject a miss. Resolve the actual point and edge against
   nearby material sites before making a wound. A shot through the gap
   between arm and ribs must pass cleanly.
3. **Follow one arrow.** Use its particular mass, velocity, edge and condition.
   Spend the remaining work on deformation, failed bonds, motion and damage
   to the point itself. An oblique contact can turn the shaft. A rib can stop
   it before the lung. On exit, continue the remaining part of the tick with
   the residual velocity. On lodging, attach the same shaft to the surviving
   local material. Moving it again loads those attachments.
4. **Follow the blood.** Begin with a finite circulating supply, a pump,
   branches feeding regions and a return path. At an opening, transfer blood
   into a local cavity, absorbent material or the world. Account for each
   transfer once. Only blood reaching the outside can leave a trail.
   Let the pump, remaining supply and lungs limit sustained work and awareness.
5. **Ask the body to act again.** For each direction of motion, sum the pull
   of connected, controlled fibres with their leverage at the joint. Check
   the surviving bones and grips against the requested load. Both hands
   matter to a bow. One holds the bow steady and one draws the string. The
   weaker link limits the draw. Give AI the same answers a player gets.

## First native trial

On a Mac, run `make arm` or choose **Practice → The Draw Hand** in a fresh
build. Click the landscape to capture the mouse. Start by holding the left
button to draw. Right-click to lower the bow without spending an arrow.

![The native practice after a shot. The path crosses the tendons. The arrow stays in the arm and the hand can no longer draw.](Images/Body/Native.png)

1. Use **J** and **K** to choose a height. Press **R** and hold still.
   The practice fires one of your three crafted arrows towards the arm.
   Cover, a turn or a step can change where it lands. The dotted line shows
   the selected height. Dark cells show actual damage projected onto the slice.
2. Try to draw again. Release to fire, or right-click to cancel. With
   **Vessel**, watch the blood supply and try the same draw a few seconds later.
   With **Tendon**, try to draw immediately. **Q** turns the arm over for
   inspection and lowers it again. **E** can recover a lodged arrow.
   Its removal leaves the damaged fibres in place.
3. **F5** saves this practice and **F9** reloads it. **Shift+R** offers a
   fresh start. Use one fresh arm per comparison or stay and accumulate wounds.

[Archery](../Game/archery.rs) sweeps the point and two edge samples through
the moving [forearm](../Game/forearm.rs) at the 120 Hz action step. Local
2 mm [Voronoi sites](../Engine/voronoi.rs) retain work spent breaking each
tissue. The weakest section along a fibre limits its contribution. The
remaining grip caps the real bow draw, which changes the outgoing arrow's
speed. A lodged shaft follows its local attachment until recovered.
The [archive](../Game/archive.rs) preserves the standalone forearm trial and a separate optional record for the full body.

The anatomy is a tapered section with simplified longitudinal structures.
The hand poses visually. Individual finger collisions and healing remain
future work. This trial uses a separate 6 mm blood grid in the forearm.
It shares the full body's logic for openings, gravity and world deposits.
The incoming shot uses a staged launch point.
The standalone forearm has its own practice slot.

Run `make test ONLY=forearm` for [six shot
paths](../Tests/forearm.rs), an occluding plate, a backing plate, recovery
and a replay across a save. Reproduce the Metal view with
`./build/hewn --shot armhit --size 1440x900 --aa msaa --hud --png build/arm.png`.
