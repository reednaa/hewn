# Body design references

These notes record sources for the [player body](Body.md) and ideas for future experiments.

## Games and physical interactions

| Study | What to look for | What to try in Hewn |
| --- | --- | --- |
| [Dwarf Fortress combat](https://dwarffortresswiki.org/index.php/Combat) and [body plans](https://dwarffortresswiki.org/index.php/Body_detail_plan_token) | Look up `BP_LAYERS` and [tissue properties](https://dwarffortresswiki.org/index.php/Tissue_definition_token). A part can contain several materials with different thickness, blood supply and function. | Define skin, fat, muscle, bone and connective tissue once. Arrange them differently around a knuckle, a rib and a thigh. Give vessels, nerves and tendons paths through those volumes. |
| [DayZ, February 2018 developer report](https://store.steampowered.com/news/posts/?appgroupname=DayZ&appids=221100&enddate=1527009568#:~:text=Let%E2%80%99s%20jump%20to%20the%20ongoing%20work) | Find “hit zones” in the February 27 entry. The team describes meshes for limbs and internal organs and the difficulty of explaining variable results. This is a design account from development. | Raise a forearm across the chest. Trace which surfaces the arrow actually reaches and how much work each absorbs. |
| [Kenshi](https://store.steampowered.com/app/233860/Kenshi/) and [RimWorld capacities](https://rimworldwiki.com/wiki/Capacity) | Kenshi makes a wounded traveller limp or crawl and changes what weapons they can use. RimWorld connects individual parts to capacities such as manipulation and sight. | Test the same hand on a bowstring, a bucket and a door. Ask how much force, reach and control each task needs. |
| [Green Hell developer interview](https://www.gamedeveloper.com/design/designing-for-survival-in-steam-early-access-hit-i-green-hell-i-) | Search for “inspection mode”. The wound is visible on the limb during ordinary play too. | Look down to check a shin. Turn an arm to see the other side. Keep the mark and any lodged shaft in place as the elbow bends. |
| [Way of the Hunter, developer diary 6](https://www.youtube.com/watch?v=gd8mF034c4Y) | Watch how the player reviews a shot with the [rewindable camera](https://store.steampowered.com/app/1288320/Way_of_the_Hunter/). | In practice, freeze the pose at impact, hide layers and step from entry to rest or exit. Use the recorded contacts to explain a surprising result. |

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

## Animation and feedback

[David Rosen's Overgrowth
talk](https://www.youtube.com/watch?v=LNidsMesxSE) is a useful study in
building responsive movement from a few poses and procedural adjustments.

[ACE3's medical system](https://ace3.acemod.org/wiki/feature/medical-system) separates blood cues, fractures and impaired movement in a way worth testing.
