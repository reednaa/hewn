# A body for the player

*Play [The Living Body](#the-living-body) for the whole character, or use
[The Draw Hand](#first-native-trial) to compare six forearm shots. The encounters
with other creatures are design proposals.*

**Can I still draw my bow?** An arrow grazes the arm that pulls the string.
There's blood on the sleeve, but the next shot feels right. Replay the shot
with the arm turned. This time two fingers slip off the string halfway through
the draw. The bow is fine. Put it down and the same hand has trouble holding
a heavy axe. You can still walk home, push a door open and pick up a light
stick with the other hand.

Try the [forearm study](Trials/Body/Forearm.html) in a browser. Compare
**Tendon** and **Vessel** at the same draw, then advance time. Drag the arrow
to find the gap between them. Each change starts from an intact arm. The
cross-section and coefficients are fictional, in game units. This is a design
experiment separate from the native simulation.

[![The arrow crosses two tendon bundles and lodges in muscle. The draw hand loses its grip while the blood supply is still full.](Trials/Body/Forearm.png)](Trials/Body/Forearm.html)

## The Living Body

Run `make body` on a Mac or choose **Practice → The Living Body**. This starts
a separate cove with a bow and three arrows. In normal Survival, look down at
your own legs or press **Q** to inspect your character outside building mode.
Incoming test shots are confined to practice.

For the blood simulation, run `make blood`. The view starts with **Right thigh**
selected. Press **R** and watch blood leave the vessels around the puncture.
Press **Shift+M** to see the same shot through the clothing view. Walk a few
steps to leave a trail. Compare the two loss counters with a fresh lung shot.

![The clothed archer, the live cross-section through the chest and the five measures of performance](Trials/Body/Player.png)

| Control | What happens |
| --- | --- |
| **J / K** | Cycle 33 points on the body, including a forearm vein. The gold ring and the cross-section follow the chosen point. Left and right refer to the player. |
| **R** | Launch one of your arrows from the indicated side. The shot is aimed when fired. Moving can make it miss. |
| **Esc**, then **Shift+click** | Shoot through the point you click from the current viewing angle. Try a gap between an arm and the ribs. Click without Shift to capture the mouse again. |
| **M** | Show the skeleton, organs and major vessels. Press again to return to clothing. |
| **Shift+M** | Show circulation through the arteries, tissue beds and veins. Press again to return to clothing. The simulation keeps running as you switch views. |
| **Q** | Switch between orbiting the body and first-person play. With the mouse captured, move it horizontally in inspection to rotate. Scroll to zoom toward the selected site. |
| **E** | Recover a lodged arrow in inspection. Tissue damage remains. |
| Hold left click | Try drawing the bow. Release to shoot or right-click to lower it. |
| **W A S D**, **Space** | Walk or jump. Compare the two legs after a knee hit. |
| **Shift+R** | Confirm a fresh trial. **F5** and **F9** save and restore this practice separately. |

![Anatomy view of the same player with the left lung selected](Trials/Body/Anatomy.png)

Try three fresh starts. Hit the **left knee** and try running and jumping.
Hit the **right tendon** and attempt another draw. Then hit the **left lung**.
Wait a few seconds and compare breathing while standing still and walking.
Try an eye shot in first person to see the loss of peripheral vision on that side.

![An arrow lodged in the left knee reduces stride while both hands retain their grip](Trials/Body/Knee.png)

[Anatomy](Engine/Anatomy.hpp) defines 17 moving regions with tapered
cross-sections. The simulation samples skin, fat, muscle, tendons, nerves,
vessels, bones, both eyes, the brain and cord, airway, lungs, heart, abdominal
organs and bladder. [Human](Engine/Human.hpp) tracks 2 mm material sites and
damaged fibres in local space. The [renderer](Engine/HumanArt.hpp) uses
those same frames. Motion, cover, mass and remaining energy decide the outcome.
The selected target supplies a launch direction. The dark marks in the slice
show damage near that plane. Wounds elsewhere stay with their original region.

### Following one shot

![Arterial flow and venous return with the right thigh selected](Trials/Body/Blood.png)

[The circulation](Engine/Circulation.hpp) moves 7,507 equal-volume packets
through two pumping chambers, the lungs and 17 regions of the body. Pressure
differences drive flow. A wound drains the local supply, and vessel damage
restricts onward flow. The game uses a five-litre scale for the readout.
Red indicates arterial flow and violet indicates venous return. The bands
move with the volume transported. **Shift+M** shows rates for both sides.

[The renderer](Engine/HumanVoxels.hpp) samples the body and vessels at 2 mm.
The packet count determines fluid volume independently of the render grid.
[Metal](Shaders/Human.metal) skips empty blocks and stops at the first visible
cell. People with matching body sections share those blocks. Movement updates
the pose of each section. Wounds change only the affected sections.

[The renderer](Engine/BloodArt.hpp) cuts the skin and clothing where the
arrow breaks the outer layer. Blood in the wound travels with the moving
section until it reaches an opening. Slower drops run down the surface.
Faster drops inherit the section's velocity, fall under gravity and collect
where they strike the world. **Escaped** counts only cells that have reached
the exterior. **Internal loss** counts blood trapped inside the body. Both
come out of the same reserve.

![Blood runs down the leg and collects on the path after a thigh shot](Trials/Body/Flow.png)

[Player physics](Engine/PlayerPhysics.hpp) transfers the arrow's lost momentum
to the regions it crossed. An off-centre hit turns the struck section. The
joint motors support the player's pose while they can still stand. Loss of
motor control releases those motors. The rigid bodies fall under gravity,
with joint limits, self-contact and collisions against the terrain. Lodged
arrows, punctures and the blood inside the player follow the same frames.
**F5** and **F9** preserve the motion, the circulating supply, drops and pools.

![The player after a fall, with the shaft still attached to the chest](Trials/Body/Collapse.png)

This is a gameplay model. Circulation uses regional pressure estimates,
limb contact uses simplified shapes and the joints have approximate limits.
Individual bone fragments, treatment, healing and NPC opponents remain
future work.

Run `make build/test-Human && ./build/test-Human` for [the body tests](Tests/Human.cpp).
For reproducible Metal captures use `./build/hewn --shot anatomy --size 1440x900
--aa msaa --hud --png build/Anatomy.png`. Other captures use `body`, `bodyhit`
and `bodyview` for the clothed figure, knee shot and first-person view. Use
`blood` for the intact supply, `flow` and `bleeding` for the two views of the
same thigh shot, and `collapse` for the landing. Use `veins` for a close view of
the forearm or `crowd` to draw 25 people. The extra 24 are poses for the
rendering trial and have no NPC behaviour.

## References to start with

| Study | What to look for | What to try in Hewn |
| --- | --- | --- |
| [Dwarf Fortress combat](https://dwarffortresswiki.org/index.php/Combat) and [body plans](https://dwarffortresswiki.org/index.php/Body_detail_plan_token) | Look up `BP_LAYERS` and [tissue properties](https://dwarffortresswiki.org/index.php/Tissue_definition_token). A part can contain several materials with different thickness, blood supply and function. | Define skin, fat, muscle, bone and connective tissue once. Arrange them differently around a knuckle, a rib and a thigh. Give vessels, nerves and tendons paths through those volumes. |
| [DayZ, February 2018 developer report](https://store.steampowered.com/news/posts/?appgroupname=DayZ&appids=221100&enddate=1527009568#:~:text=Let%E2%80%99s%20jump%20to%20the%20ongoing%20work) | Find “hit zones” in the February 27 entry. The team describes meshes for limbs and internal organs and the difficulty of explaining variable results. This is a design account from development. | Raise a forearm across the chest. Trace which surfaces the arrow actually reaches and how much work each absorbs. |
| [Kenshi](https://store.steampowered.com/app/233860/Kenshi/) and [RimWorld capacities](https://rimworldwiki.com/wiki/Capacity) | Kenshi makes a wounded traveller limp or crawl and changes what weapons they can use. RimWorld connects individual parts to capacities such as manipulation and sight. | Test the same hand on a bowstring, a bucket and a door. Ask how much force, reach and control each task needs. |
| [Green Hell developer interview](https://www.gamedeveloper.com/design/designing-for-survival-in-steam-early-access-hit-i-green-hell-i-) | Search for “inspection mode”. The wound is visible on the limb during ordinary play too. | Look down to check a shin. Turn an arm to see the other side. Keep the mark and any lodged shaft in place as the elbow bends. |
| [Way of the Hunter, developer diary 6](https://www.youtube.com/watch?v=gd8mF034c4Y) | Watch how the player reviews a shot with the [rewindable camera](https://store.steampowered.com/app/1288320/Way_of_the_Hunter/). | In practice, freeze the pose at impact, hide layers and step from entry to rest or exit. Use the recorded contacts to explain a surprising result. |

## How it should feel

Show the chest, arms, hands, legs and feet when the player looks down. Use
one pose for the view, shadow, collision, clothing and equipment. Anchor the
camera near the eyes and damp the view separately. Let the hand that misses
its grip actually fall away from the handle. [David Rosen's Overgrowth
talk](https://www.youtube.com/watch?v=LNidsMesxSE) is a useful study in
building responsive movement from a few poses and procedural adjustments.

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

## Drawing the anatomy

- **Arm and hand.** Compare [this forearm section](https://etc.usf.edu/clipart/55400/55440/55440_forearm.htm)
  with the [OpenSim model overview](https://opensimconfluence.atlassian.net/wiki/spaces/OpenSim/pages/53084226/Overview%2Bof%2BOpenSim%2BWorkflows).
  The section shows which structures share a slice. Follow each bundle to
  the joint it moves. A cut through one muscle can spare its neighbour.
- **Head and eyes.** Use the [SPL head and neck atlas](https://www.openanatomy.org/atlas-pages/atlas-spl-head-and-neck.html)
  for the skull and neck and the [National Eye Institute diagram](https://www.nei.nih.gov/eye-health-information/healthy-vision/how-eyes-work)
  for the path from cornea to retina to optic nerve. Test a closed lid, a
  clouded view and an interrupted signal as three different states.
- **Internal organs.** Use [BodyParts3D](https://dbarchive.biosciencedbc.jp/en/bodyparts3d/download.html)
  and the [SPL abdominal atlas](https://www.openanatomy.org/atlas-pages/atlas-spl-abdomen.html)
  to check shape and placement. Give each organ a volume and a job. Model a
  liver wound that leaks into the abdomen while the skin looks almost dry.
  Let reduced pumping affect every region supplied by the heart.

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
   [ACE3's medical system](https://ace3.acemod.org/wiki/feature/medical-system)
   separates blood cues, fractures and impaired movement in a way worth testing.
5. **Ask the body to act again.** For each direction of motion, sum the pull
   of connected, controlled fibres with their leverage at the joint. Check
   the surviving bones and grips against the requested load. Both hands
   matter to a bow. One holds the bow steady and one draws the string. The
   weaker link limits the draw. Give AI the same answers a player gets.

## Three bodies worth testing

**A living archer.** Give an NPC the player's body and a different controller.
Have it loose an arrow, take a hit, then try the same draw again. It might
take a shorter shot, switch hands, drop the bow or retreat. Swap controllers
and replay the same inputs. The physical results should agree.

**A zombie.** For a first fictional variant, keep the human skeleton, tendons
and motor pathways. Give it a source of movement independent of circulation,
breath and pain. A leaking arm can still pull. A disconnected hand cannot.
If the legs fail, the arms that can still grip can drag it forward.
[Dambuster's FLESH breakdown](https://gameinformer.com/exclusive-interview/2023/01/30/how-dead-island-2s-flesh-system-procedurally-breaks-skin-and-bones)
is a graphic visual reference for exposing successive layers on a moving
zombie. Drive those visible changes from the material that actually separated.

**A spider.** Start with the [Australian Museum's illustrated anatomy](https://australian.museum/learn/animals/spiders/spider-structure/).
Put the load on an outer shell with jointed legs, give the eyes separate
views and model a shared haemolymph supply. Look at **figure 1** of the
[tarantula gait study](https://pubmed.ncbi.nlm.nih.gov/40525284/). Juveniles
changed footfall patterns after losing two legs and spread their remaining
legs wider. Try a spider that can still chase across a flat floor but has to
turn to find purchase on a narrow branch. Which legs remain matters.

## First native trial

On a Mac, run `make arm` or choose **Practice → The Draw Hand** in a fresh
build. Click the landscape to capture the mouse. Start by holding the left
button to draw. Right-click to lower the bow without spending an arrow.

![The native practice after a shot. The path crosses the tendons. The arrow stays in the arm and the hand can no longer draw.](Trials/Body/Native.png)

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

[Archery](Engine/Archery.hpp) sweeps the point and two edge samples through
the moving [forearm](Engine/Forearm.hpp) at the 120 Hz action step. Local
2 mm [Voronoi sites](Engine/Voronoi.hpp) retain work spent breaking each
tissue. The weakest section along a fibre limits its contribution. The
remaining grip caps the real bow draw, which changes the outgoing arrow's
speed. A lodged shaft follows its local attachment until recovered.
The [archive](Engine/Archive.hpp) preserves the standalone forearm trial and a separate optional record for the full body.

The anatomy is a tapered section with simplified longitudinal structures.
The hand poses visually. Individual finger collisions and healing remain
future work. This trial uses a separate 6 mm blood grid in the forearm.
It shares the full body's logic for openings, gravity and world deposits.
The incoming shot uses a staged launch point.
The standalone forearm has its own practice slot.

Run `make build/test-Forearm && ./build/test-Forearm` for [six shot
paths](Tests/Forearm.cpp), an occluding plate, a backing plate, recovery
and a replay across a save. Reproduce the Metal view with
`./build/hewn --shot armhit --size 1440x900 --aa msaa --hud --png build/arm.png`.
