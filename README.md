# Hewn

A first-person survival prototype for Apple Silicon. Start empty-handed in a generated valley, knap a stone, bind it to a branch and build a home. The pieces keep their shape and history as you work them.

[**Download Hewn for macOS**](https://github.com/reednaa/hewn/releases/latest/download/Hewn.app.zip) · [Release notes and checksum](https://github.com/reednaa/hewn/releases/latest) · [Build from source](#build-and-inspect) · [Design and trials](Docs/README.md)

![Pines and wildflowers overlooking the sea arch](Output/Field/Meadow.png)

[Low pine](Output/Field/LowPine.png) · [Autumn river](Output/Field/Amber.png) · [Tarn](Output/Field/Dusk.png) · [Replay a soil impact](Output/Field/Ground.html) · [Inspect the shelter](Output/Field/Shelter.png) · [See a cut section in a footing](Output/Field/Timber.png)

[Try the crafting study](Trials/Crafting/index.html) in a browser. Open the HTML file locally and drag one stone onto the other, or tap each stone in turn. This standalone prototype uses simplified material rules and its own journal files. It leaves game saves untouched.

## Play

On an Apple Silicon Mac running macOS 14 or later, unzip `Hewn.app.zip` and open `Hewn.app` in Finder. The app includes its shaders and practice starts. The release uses an ad hoc signature and has not been notarized by Apple.

In a new [valley](Docs/World.md) you start with empty hands and a logbook. Use **Game → New Valley…** and enter **7** for the [riverbank start](Docs/Images/Valley/River.png). Leave the seed blank to explore somewhere new. A new valley is a kilometre across, with woods, heath, marsh and crags that follow the ground and its rivers. Thick growth slows you down, and nature slowly takes back footprints, chips and holes that nothing protects. Click the landscape to look around and use **WASD** to move. Press **E** to pick up what you’re looking at. You can also click with empty hands. **I**, **Tab** or a right-click with empty hands opens the inventory. **Esc** releases the pointer.

### Share a survival world

Use the same build of Hewn on each Mac. In a valley or classic landscape, choose **Multiplayer → Host Private World**. Hewn copies a private invite. Send it only to people you want in the world. Whoever has the invite can join until you end the session. The host and all human and agent guests share eight places. Practice, study and tools stay solo.

On another Mac, choose **Multiplayer → Join by Invite…** and paste the invite. **Find LAN Hosts…** shows nearby addresses using Bonjour. If needed, replace just the address and UDP port before the first slash in the invite. Direct connections need a reachable IPv4 address. Hewn has no relay, matchmaking service or automatic router configuration.

The host simulates each action and renders a separate 1280 × 720 view for each guest. Network guests receive compressed frames over QUIC. More players and slower connections increase input delay. Stay near each other to see tools, arrows and falling timber in motion. Use **Send Chat…** to talk to the group or **Point** to mark a surface for eight seconds. Players can share a construction site and baskets. Picking up a piece or hitching the cart gives one person control of it until they release it.

**Players…** lets the host remove a guest for the session. **Leave or End Session** closes your connection or, as host, saves and closes the session. The host also saves every five minutes of simulation. A departing guest releases hauled objects immediately. Their body remains vulnerable for 30 seconds of play and then leaves the simulation. Return with the same local identity to resume with your position, body, injuries and pack. Keep the identity files under `~/.hewn` private. Changing your display name leaves your identity intact.

### Play with Codex

Open a survival world and choose **Multiplayer → Allow Local Agents**. This works on its own or alongside human guests. It enables a private socket for processes running as your Mac account. Turn it off to disconnect those agents. It is separate from the read-only inspection tool. You can ask Codex in an active chat turn to join you, look around, walk, gather materials or help with a project. Codex issues actions during the turn. It does not keep watching or acting after the turn ends. An agent connection times out after three minutes without requests.

From the repository root, try these commands with the game running.

```sh
Scripts/hewn-agent join --name Codex
Scripts/hewn-agent observe
Scripts/hewn-agent snapshot /tmp/hewn-codex-view.png
Scripts/hewn-agent act '{"op":"move","forward":1,"right":0,"ticks":36}'
Scripts/hewn-agent wait
Scripts/hewn-agent act '{"op":"chat","text":"I am by the river."}'
Scripts/hewn-agent cancel
Scripts/hewn-agent leave
```

Use a new filename for each snapshot. `Scripts/hewn-agent actions` lists precise grip, placement, workshop, keyboard and pointer controls. `act` accepts one JSON command or up to 48 in order. Earlier actions remain applied if a later action fails. Use `act --tick N` to reject requests based on an observation over five simulation seconds old. One second is 120 ticks. Timed controls last at most ten seconds. Use `--pid N` before the subcommand to choose a game and `--identity NAME` to keep separate agent characters. Treat in-game names, notes and chat as player content.

### Treat injuries

Choose **First Aid → Make Bandage** with two pieces of fibre and one cord, or **Make Splint** with two suitable sticks and two cords. Free your hands. For yourself, press **Q** and cycle through body targets with **J** and **K**. To help another player, return to first person and face the wounded area within reach. The same actions work on an unconscious player.

**Hold Pressure** controls an opening for up to 15 seconds. Applying a bandage takes two seconds and fitting a splint takes three. Stay in reach until the action finishes. Anyone close enough can remove a treatment if they have room to carry it. Dressings wear as they absorb blood. Splints support an injured limb. Controlled minor wounds and lost blood recover over minutes of active play, twice as quickly while still. Severe damage persists. A player who cannot move can choose **Respawn Empty-Handed…**. Their gear, logbook, dressings and embedded arrows stay where they fell.

### Break wood by hand

Thin wood needs no axe. Aim at a bush stem, a bough, a sapling or a stick within reach and **hold E** to bend it until it snaps. The prompt appears only where two hands stand a chance, up to about 3 cm for green wood. Oak holds longer than willow, and rotten wood gives way sooner. Keep pulling if the fibres start to tear. A crack stays in the wood even if you let go. A stick broken off a plant goes into your pack if there is room. Sticks shaped at the bench break by the same rule.

### Remove branches

Equip an axe with **2** and let the fallen wood settle. Aim at a side branch and **hold E** to cut just that branch, or aim at the trunk to work along the tree. The white outline shows the stem to keep and the rings mark the cuts. Release **E** once the bar fills. A quick tap still picks up or hauls the wood.

The player crouches, walks to each cut and swings until the wood gives way. Thick branches can take several blows. Move, click or press **Esc** to stop. Cuts stay in the wood. If a branch is blocked, approach it from the other side or use a normal left-click swing. Pick up the fallen pieces with **E** once they settle.

### Read the white marker

The **solid line** shows where the tool should touch first. The **dashed line** gives an immediate estimate of how far the blow might spread. Hold your aim steady for about 0.12 seconds and the outline starts following the material. **Translucent white** fills in the stone, wood or soil likely to come away. A fitted piece can light up if the blow would break its joint.

Try **Practice → Chip a Boulder**. Hold **Control** to crouch, aim near an edge and wait for the patch to take shape. Scroll to turn the tool and compare the new prediction. Click to strike. Waiting adds detail without adding force. The preview can stop partway through a complex cut, so an unmarked area can still break away. Toggle it under **View → White Contact Estimates**.

### Break a larger piece off a boulder

Try **Practice → Split a Scored Boulder**. Hold **Control** to stay low. The hammer starts aimed inside a groove. Keep it still until you see the white patch fill, click once and give the crack time to spread. Look down beside the boulder as the piece falls. Aim at the settled stone until its weight appears and press **Shift+E** to pick it up. You can also press **1** for empty hands and use **E**. A large loose piece can be struck again where it lands.

The quickest way to a big blank is an edge. Mount a hammer head of 2 kg or more and strike the top of a boulder squarely, 8 to 11 cm in from a steep side. The crack runs out through that side, so a few blows free a slab of about 5 kg. Strike closer in for a thinner flake. Repeat blows on the same spot, because each one deepens the same crack. A slab and a heavy hammer can weigh more than you can carry together, so set the hammer down first. Pair the slab with a striker and choose **Pick** for a long, heavy head.

Away from an edge, use a point to cut a groove around the piece you want. Start with something about a hand span across. Deepen shallow stretches and close gaps. Aim a broad hammer face inside the groove, as squarely as possible. A dashed rim without fill means the estimate has not yet found a release. Keep working the shallow sections or try a heavier blow. The same swing control handles both chipping and splitting. A large piece may need several blows.

### Inspect a running game locally

Enable **View → Allow Local Inspection** in the game. From the repository, run `Scripts/hewn-inspect snapshot` to save the rendered game frame to `build/inspection.png` and print the matching state. Pass `--output path.png` to choose another file. Use `target`, `fracture`, `events`, `inventory` or `performance` instead of `snapshot` for text alone. Select a particular game with `--pid NUMBER`. Keep the game rendering while requesting a frame.

The switch starts off. While enabled, processes running as your macOS user can request these read-only reports over a private Unix socket. The image comes directly from the game. Turn the switch off or quit to close the socket.

### Make a crafting bench

1. Find two loose stones, a handle-sized piece of wood and six blue flax stems. Look along the water’s edge for stones. Their size, shape and weight vary. A palm-sized one makes a better axe blank than a pebble.
2. Drag one stone onto the other. Hover over the heads to see the cuts, then choose **Axe**. **Swap stones** exchanges the blank and striker. Your character sits down and chips the stone over six blows. **Space** pauses the work. Pair the unfinished stone with a striker to resume. Each completed cut survives a save and the flakes land nearby.
3. Drop two fibres together or select a stack and click **Twist**. Make three cords. Drag any two of the head, wood and one cord together. Drop the third onto the work area. Press **2** to equip the axe.
4. Cut through a tree, let it settle and use **E** to haul the wood. A fallen tree works too. Bring a sound length at least 1.1 m long and about 8 cm thick. Press **N** with the axe and two remaining cords in your inventory. Aim at dry ground and click to set the bench. **Shift+N** toggles the hints.
5. Aim at the bench and press **E**, or press **P** nearby. A bench holds a log still, so boards come out wider and less is hewn away. **Designs** opens the detailed recipe editor and needs a bench.

**P** also opens the work list away from a bench. You can make a frame backpack, split boards, bind a door, weave wattle and thatch, or open **Projects** for the bloomery and cart wherever you stand.

### Build by hand

The first set of boards offers to embed its foot in soil. Aim at a side edge to extend the wall, or the top to add another course. Turn the new piece around the edge for a corner. Splitting a log takes an axe. A log long enough for several lengths gives a wider panel. A split door needs two cords. Without an axe or a log, two sticks and eight flax stems weave a low door. Either kind takes one more cord to hinge. Fit it to a side edge, leave build mode and press **E** to swing it. For flooring, turn boards flat with **T** and use **Rest**. Thatch starts pitched when it meets a wall. **B** enters or leaves free building. **F** cycles the three ways to place a piece. Hold **Option** to move it freely. See [Build a shelter](#build-a-shelter) for controls.

**Shift+B** still opens the original house plans. Saves with an existing spindle keep their delivery controls.

### Keep a logbook

Press **J** and scroll, use the arrow keys or click a chapter. A journal entry marks its location on the map. The book can be dropped and recovered. Water, fire and blood leave marks, and the edges deteriorate with use. Copy your notes at a bench for four fibres and one cord. If you lose the book, you can bind a blank one. Saved designs remain in your recipe library.

### Try drag-and-drop immediately

Choose **Practice → Inventory and Crafting** to start with real sticks, stones and fibres from the cove. This practice uses the detailed editor. In survival, choose **Carve by hand** when pairing stones, or open **Designs** at a bench.

1. Drag one stone onto another. Aim on the large model. **Turn** changes the view and **Aim** returns to the surface. Set the strike energy and click **Strike**. Check the shape of each fragment in the pack.
2. Select fibre and click **Work on**, then **Twist**. Two fibres make a cord. Drag a stick onto the stone you want as a head. Adjust where it meets the handle and click **Bind**.
3. Choose **Swing** and equip your tool. Scroll to present another face. A thin, wide edge cuts, a point concentrates pressure and a flat face spreads a blow. Unlash a tool to recover the same worn pieces.
4. A [solid white outline](Docs/Images/Crafting/knap.png) shows predicted contact. A softer, broken line estimates the affected region. Moving the tool, changing the angle or hitting a moving object can change the result.

For guided practice use **Journal → Knap stone → Start recipe**, then follow the suggestions for cord and a mounted stone.

**Practice → Return to Survival** takes you back to your original landscape and pack. The two worlds have separate save files.

### Adjust the display

The window renders at the display’s native pixel density with 4× MSAA and a 110% interface. Resize the window freely or press **⌃⌘F** for full screen. Compare [the previous and current picture](Docs/Images/Display/BeforeAfter.png) or inspect the [cove](Docs/Images/Display/Cove.png) and [workshop](Docs/Images/Display/Workshop.png) at full resolution.

- Hover over a shortened label to read its full text. Press **⌘+** or **⌘=** to enlarge the interface, **⌘−** to shrink it, and **⌘0** to return to 110%.
- If movement feels slow on a large display, choose **View → World Resolution → 85%** or **70%**. Text, controls and item previews keep their native resolution.
- **View → Anti-Aliasing** changes edge smoothing. Ultra is expensive at full screen. The app remembers your choices. **View → Reset Display Settings** restores the defaults.

### Arrange your gear

Use **I** or **Tab** for inventory. **J** opens the logbook. **P** opens the work list, with more to do at a bench.

- The day pack has a 9 × 6 grid and 240 mm of depth. A woven frame pack expands it to 12 × 9 and 340 mm. Drag a piece by any occupied cell. **Rotate** turns its footprint. The hands and sling hold long pieces outside the grid.
- A small bar shows used depth. Cord and fibre compress. Their mass stays the same. Hold **Shift** when dropping matching footprints to stack them. **Next layer** brings another piece to the top. Drag it off to split the stack. The workbench also lists each layer individually.
- Click an object to inspect it. Drag the large model to turn it. Click a component to see where it came from and **Back** to return. **Unlash** recovers the parts of a joint.
- Drag items onto quick slots **2–5**. Click a slot to equip that exact piece, or right-click to restore the default. Slot **1** frees your hands.
- Select a piece for its available actions. **G** throws the selection. **Drop** leaves it loose in front of you. **Place in world** opens a building preview. Aim, scroll for reach, then click to fit it or right-click to cancel.
- Open a [basket](Docs/Images/Display/Storage.png) with an empty-handed click or **E**. Drag a piece to an empty slot on the opposite side, double-click it, or use **Store matching items** or **Take matching items**. The weight bars show how much room each side has.

World saves keep rotations, layers, names, quick slots, project components and furnace progress.

### Try a tool immediately

Choose a scene from the **Practice** menu. In tool practices, click once in the landscape to capture the mouse, then click again to swing.

| Practice menu | What to try |
| --- | --- |
| Inventory and Crafting | Open the pack with gathered materials and make your first mounted tool. |
| Fell a Pine | Strike the trunk with the axe, then move around it to reach the remaining wood. |
| Chip a Boulder | Hold **Control** for a moment to crouch, then swing the axe at the rock. |
| Cut Wood with a Pick | See how the point cuts into a pine. |
| Break a Shelter Post | Strike the near corner post and step away from the frame. |
| Brush a Low Pine | Walk into the leaves, back away, then click to cut through the moving bough. |
| Cut Meadow Grass | Hold **Control** to crouch, swing low, then walk through the loose clippings. |
| The Living Body | **J / K** chooses a target. **R** sends an arrow. **M** reveals the skeleton and organs. **Shift+M** shows blood voxels. **Q** switches to first person. |
| The Draw Hand | Use **J / K** to choose a path through the forearm. Press **R**, then hold click to test your grip. |
| Hull Breach | Stand behind a thin steel hull in space and press **R** to fire. **J / K** changes the hull, **Z / X** the charge, **B / N** the distance, **G** the weapon and **F** the pace. A panel shows what caused each wound. |
| Mower Sandbox | Click or press **Space** to power the blades. Walk with **W**. Use **J** to lower the blade and **K** to raise it. |

Use **Practice → Restart Current Practice** for a fresh attempt or **Practice → Return to Survival** to pick up where you left off. Each practice keeps its own progress and saves. Powered equipment stays in the sandbox.

### Try the meadow

Follow a flower as the wind blows. Step across it, walk back and look at which blades spring back. Run and land in the same place for a heavier imprint. Cut through the stem and follow the head as it falls. Loose clippings can move again underfoot or meet another edge. In the mower trial, take a second pass at the same height and then lower the blade. Only material that crosses the rotor can be cut.

Press **8** to visit the autumn river. Look down as you walk through the fallen leaves. Each leaf keeps its shape and location when you kick it and walk away. [Grass and leaf checks](Trials/Growth/README.md) explain what the engine tracks and which approximations remain.

### Moving and saving

Hold **Shift** to run, **Control** to crouch and press **Space** to jump. Press **7**, **8** or **9** to visit the classic landscapes. **Game → Return to Valley** gets you back. **Practice → Return to Survival** restores the survival slot you left.

**Save before quitting.** Use **⌘S** to save the current landscape. To restore it, select the same mode and landscape and press **⌘O**. The function keys **F5** and **F9** also save and load. **Game → Continue Last Saved Valley** reopens the most recently saved valley. **Game → Open Valley…** lets you pick a different one. New valleys get separate files even if you reuse a seed. Valley saves live in `~/Library/Application Support/Hewn/Saves/v28/Worlds`. Classic saves live in `Saves/v28`. The personal recipe library lives alongside that folder in `Saves/Library.hewnrecipes`. The command-line build uses `Saves` in its working directory unless you pass `--save-dir`.

Hewn writes version 28 world saves and opens no other version. While the save format is still changing, a new version leaves earlier worlds behind. Their files stay in the folder of their own version. A recipe library or package in an earlier format does not open either.

The [contact study](Trials/Contact/README.md) explains how to generate the practice starts for the four optional command launchers. Keep those launchers beside their matching app and Field directory. The [0.9.1 game checks](Trials/Performance/player-091.txt) cover the practice menu. Current workshop tests cover [dragging and item selection](Tests/panels.rs), [material work and free construction](Tests/workshop.rs) and [library sharing](Tests/recipes.rs).

## From two stones to a sharpened stick

Open **Designs** at the bench or use **Practice → Inventory and Crafting** for the detailed controls below.

1. Gather two stones and a stick. Open the **Journal**, choose **Knap stone** and click **Start recipe**. The [workbench](Docs/Images/Crafting/shape.png) fills the two slots with suitable pieces. Drag a different stone into a slot to replace it. You can also click the stone, then click the slot.
2. Follow the white outline. Click **Strike** to try the suggested cut, or drag over the model to move the line first. A light blow may start a crack. Strike again to extend it. Each fragment is still stone. Its new edge determines whether it can scrape wood.
3. Click **Next / Sharpened stake**. The guide looks for a sharp stone and a stick. Try **Scrape** once, then **Repeat passes**. This repeats consecutive scrapes or grinds on the same piece with the same tool. It stops for a missed cut, an incomplete step, a change of tool or after 32 passes.
4. On the result screen, **Save recipe** traces how you made the piece, including earlier work on the edge. To use a finished stick, select **Thrust**, click **Set grip**, click near the base, then **Equip**.

For a cutting tool use **Bind a stone to a handle**. Drag the stone close to the end of the stick. **Adjust fit and angle** opens the fine controls. Set the grip near the other end. A hard blow can loosen the binding.

## Work iron and build a cart

1. Look for rust-colored seams on exposed rock and wedged stones. Crouch and turn your mounted head until you see the contact outline. Strike to free ore. With empty hands, click a settled chip to recover it.
2. Face level ground, press **P**, open [**Projects → Charcoal bloomery**](Docs/Images/Crafting/projects.png) and fit three stones, a stick and a cord. Select each piece and use the fit button or drag it into the project.
3. Load ore and char wood until you have about as much charcoal as ore. A quarter of the wood stays as charcoal, so a kilogram takes about four kilograms of wood. Choose **Pump bellows**, or look at the furnace and press **E**. You stay at the bellows until you press **E** again, walk away or run out of charcoal. The bar at the bottom shows how much of the ore is iron.

   Smelting takes as long as the fire needs. From cold, a kilogram of rich nodules takes about 9 minutes and 860 g of charcoal and gives some 380 g of iron. Two kilograms take about 15 minutes and 1.5 kg. A furnace that is still warm is faster, and one that never holds more than a stick or two of charcoal takes twice as long. You can draw what is ready at any time once the slag runs, above about 950 °C. The rest comes out as cinder, which can go in again. Left alone, the fire glows on slowly and doesn't smelt.
4. Drop a cool stone of at least 150 g onto the hot iron and choose a head. Drawing the iron returns you to the inventory. Six rounds of hammering shape it, and all of the iron stays in the piece. A pick takes 220 g, an axe or hammer 180 g, a knife 45 g and an arrowhead 8 g. Iron cools in the air and under the hammer, small pieces much faster than big ones. A kilogram stays workable for about five minutes, an arrowhead for less than one. If it cools below 640 °C, reheat it and continue. Bind the head as you would a stone one.

   For free shaping, choose **Carve by hand**. Select **Flatten**, **Draw**, **Taper** or **Dish**. Aim and double-click the model to hammer, or click the action button. Turn the model between blows. Below 640 °C, put the iron back into the bloomery and pump until it glows at 850 °C. Fit a handle to the finished piece as you would with stone.
5. Start the **Roller cart** on a separate patch of ground. Fit two rails, two round sticks as rollers and two cords. Load cargo, hitch the cart, close the pack and walk. Park and unload it to recover the parts.

You can build one of each project per landscape. Return to the site to work on it. These two builds use fixed sequences. You can still place and hinge individual pieces freely using **Place in world**.

## Design and share

Choose **+ New recipe** for a fresh draft. Pick an action and drag real pieces from **My items** or stand-ins from **Models**. **Add step** records the current setup. **Undo step** reopens the last addition. **Trace steps** learns a design from the selected object or, in Place or Hinge mode, from nearby construction. **Save recipe** includes the step you are editing. Save drafts before starting a different guide or leaving the landscape. A world save keeps guide progress and the last 512 recorded operations.

### Optional shortcuts

Use **I** or **Tab** for inventory, **J** for the logbook, **P** for the work list, **B** for free building and **H** for controls.

| Workshop controls | Action |
| --- | --- |
| **J / K** or **Shift+J / Shift+K** | Choose a target or second piece |
| **O** or **Shift+O** | Cycle operations in either direction |
| **N**, **M** | Cycle through stand-ins for the target and tool |
| **C**, **Shift+C** | Set target or tool dimensions in metres, fractional tolerance and the finished tip goal in mm. Zero skips a dimension or goal. |
| Left drag, right drag, wheel | Aim or position, orbit the view, zoom |
| **R T Y**, **← →** | Rotate on three axes and change depth. Shift reverses rotation or takes larger depth steps. |
| **+ −**, **Z** | Set effort or the number of fibres in a weave. Z picks a cut side or seats a placed part on the ground. |
| **G+click**, **Q**, **E** | Set grip, choose swing, thrust, scrape, scoop or draw, then equip |
| **A**, **I**, **Backspace** | Append the current step, insert the selected recipe, or return to the previous draft step |
| **V**, **Shift+V** | Link the previous output to the target or tool |
| **F**, **↑ ↓**, **L**, **D** | Search, select, follow, or edit a copy of a design |
| **S**, **U** | Save including the current step, or learn from the selected object |
| **P**, **Esc** | Return to inventory or leave the workshop |

### Sketch a recipe before gathering

For a two-step cutting tool, choose **+ New recipe** and leave the first operation on **Strike**. Under **Models**, drag a stone into each slot. Aim the cut and click **Add step**. Choose **Bind** and drag a stick into the first slot. Open **Adjust fit and angle** and click **Link 2** to use the earlier stone result in the second slot. Set the grip and angle, then click **Save recipe**. When you follow it, bring two stones, a stick and a cord. To include making cord, select the **Cord** recipe and choose **Add to current draft** before recording the strike.

### Share a design or library

**Save recipe** records the name, author, collection and description. Keep a variant or add a revision to a personal design. A saved recipe becomes available in every landscape. Use **Share** or the Mac **Recipes** menu to export the selected design, its collection or your entire library. A portable `.hewnrecipes` file includes the referenced designs. It contains instructions and metadata. Recipients gather their own materials.

Try **Recipes → Import** with [Camp.hewnrecipes](Output/Field/Camp.hewnrecipes). Check the preview and confirm the import. On level ground with two sticks and two fibres, select **Pivoting crossbar**, click **Start recipe** and apply each of the three steps. Press **Esc**, aim at the arm and press **E** to pivot it. Importing the same file again skips duplicates. Conflicting designs get variants and their callers follow the imported versions.

## Field guides and equipment

Select a guide to check its first step. The pack stays visible while you work. Numbers on the tiles match the slots on the bench. Some guides require a sharp edge or a particular length as well as enough material.

| Work | Materials |
| --- | --- |
| Mounted head | 1 stick, 1 stone or iron piece, 1 cord |
| Bow | 2 springy sticks, 2 cords |
| 3 arrows | 1 suitable stick, 1 stone piece, 1 cord |
| Spade | 2 sticks, 2 stone pieces, 2 cords |
| Frame pack, 8 to 26 kg capacity | 2 sticks, 6 fibres, 2 cords |
| Basket | 4 sticks, 8 fibres, 2 cords |

Use **1** for hands and pin your pieces to **2–5**. Hold left mouse to draw and release to shoot. Right click cancels. **E** recovers arrows. A thin pointed shaft can serve as a projectile when the arrows run out. With the spade, aim down and click to dig. Hold right mouse to pour or add Shift to throw.

Choose **Woven basket** at the bench. Apply it on dry ground. **E** opens a basket. Double-click or press Enter to transfer an object. Shift transfers the group. **X** dismantles an empty basket.

## Try the physics

- Swing the axe into exposed rock and inspect the same tool in your pack. The edge can lose material and the rock keeps the cavity. Unlash the axe and the individual stone pieces retain their scars.
- Try the pick on a trunk or a fitted post. Aim a low swing through grass. The moving edge can cut grass before the first solid contact stops the tool.
- **G** throws the equipped object. With empty hands it selects a carried stone. In the inventory, select a carried object and press **G** to throw that particular one. Long objects need space to clear the hand.
- Strike a support after building. A failed joint can release a wall or roof. Use a tool on a basket to spill its contents. Keep clear of the fall.

The [ground replay](Output/Field/Ground.html) opens locally. A [still view](Output/Field/Ground.png) shows the final footprint. Choose **Stone impact** to see where the crown hit. Step through the next frames with the slider to see where displaced earth accumulated.

## Build a shelter

Press **B** and choose a carried piece with **Q**, or pick **Place in world** in the pack. Haul long timber with **E**. Aim at a surface, rotate with **R T Y**, then click. Hold **Option** for free aim and scroll to change distance. **Shift** gives finer turns and reach. **B** or right-click exits.

In survival, **F** cycles through three actions.

| Action | Result |
| --- | --- |
| Rest | Release the selected object. It can slide, tip or float. |
| Embed | Drive an upright end into soil. The displaced soil moves to the rim. |
| Join | Bring two surfaces close and spend a separate length of cord. **H** fits a hinge instead of a fixed tie. |

Aim at an installed member and press **X** to recover it. Removing a support can bring the rest down. Press **E** to swing a hinged member. Classic practice sessions keep their original automatic ground seating.

For a compact example, use the **A-frame shelter** guide on level ground. The first placement fixes the site ahead of you. Bring one long log at a time and reopen **Designs** at the bench to continue. Twelve alternating rafters form the roof. The Sheltered indicator checks overhead coverage. To weave a screen, choose two wooden rails, drag to set the gap and use **+ −** to set the number of fibres. The finished assembly can itself become a wall, door or roof piece.

## Keep what you build

The land slowly takes back every change. Footprints close within minutes, chips sink into the litter within the hour and cut grass grows again in an hour or two. An open hole knee deep is a shallow dip after five hours.

- Line a pit with boards, logs or stone and its walls stay up. Put a roof over it to keep the soil dry.
- Wood rots where it is wet. Keep timber off the ground and under a roof. Oak lasts more than twice as long as pine.
- Moss and shelf fungi mark logs and stumps that have gone soft.
- Leave the stump of a hazel or willow alive and it grows new poles.
- Look at a fitted piece with empty hands to read its condition and the cause.

Time stands still while the game is closed.

## Build and inspect

Run `make body` for [The Living Body](Docs/Body.md#the-living-body). Click the
landscape to capture the mouse, rotate with the mouse and scroll to the selected
area. Press **Esc** and **Shift+click** anywhere on the player for a free shot.
**Shift+R** offers a fresh start. In Survival, use **Q** outside building mode
to inspect your player, then **M** to look inside. Practice wounds stay in practice.

Run `make blood` to start with the blood voxels visible. Press **R** for
a shot through the selected thigh, then **Shift+M** to watch the blood run
down the leg and pool on the ground. [Compare the two views](Docs/Body.md#following-one-shot).

Run `make arm` to try [The Draw Hand](Docs/Body.md#first-native-trial) in the cove.
Select a shot height with **J** and **K**, press **R** to send an arrow towards
the right forearm, then hold left mouse to test your grip. **Shift+R** restarts
the practice after confirmation. [View the native trial](Docs/Images/Body/Native.png).

Run `make test` for the simulation and layout tests. On a Mac with an active display, `make test-display` checks Metal rendering and `make test-controls` drives the native window with local mouse events. See [display measurements and replay instructions](Trials/Display/README.md).

Install the Xcode command line tools and a stable [Rust toolchain](https://rustup.rs). Cargo fetches bindings for the macOS frameworks. The engine generates its own geometry. Blender and an MCP connection are optional.

```sh
make app
make package
make play
make practice
make test
make bench
./build/hewn --shot workshop --hud --png build/workshop.png
./build/hewn --shot slice --time 0.9 --png build/slice.png
./build/hewn --shot injury --time 1 --png build/injury.png
./build/hewn --tools
./build/hewn --shot cutaway --window-test 430 --hud --fps 60 --report build/live.csv
```

Run launch commands individually. The tools sandbox exposes a test mower with **G** and a shovel with **F**. Space toggles mower power. **O** cycles anti-aliasing, **U** toggles the overlay and **T** toggles the camera tour. Run `bash Trials/Growth/Film.sh` with FFmpeg for the vegetation recording. Run `bash Scripts/Film.sh` with FFmpeg to reproduce the silent slow-motion film. Run `bash Trials/Machines/Film.sh` with FFmpeg to film the petrol engine at work. Add `--open 0.3` to a shot to open whatever stands in the middle of the picture, 0.3 m deep. The comparison shots `looks` and `sunlight` ignore it. Run `sh Trials/Contact/build.sh` with Node installed to rebuild the interactive map. [Replay and practice checks](Trials/Contact/README.md) explain how to test the recordings and regenerate the starts.

Saving a landscape keeps the homesite, deliveries, spindle and any partly twisted pair of stems. The first-person build uses the same simulation as the captures. Food, exposure, continuous structural loading and general machinery remain future work. See [Design](Docs/Design.md) and [Architecture](ARCHITECTURE.md) for the physical rules and current approximations. The [resolution tests](Trials/FineMatter/README.md) cover local wood and stone down to 4 mm in play and experimental wood down to 1.25 mm.

## Releases

[GitHub Actions](https://github.com/reednaa/hewn/actions/workflows/macos.yml) runs the tests and packages the app on pull requests and pushes to `main`. To publish, update `CFBundleShortVersionString` and increment `CFBundleVersion` in `Game/Info.plist`, commit the change and push a matching `vX.Y.Z` tag. The tag build checks the version, runs the tests, verifies the unpacked app and publishes `Hewn.app.zip` and its SHA-256 checksum. To verify a download, put both files in the same directory and run `shasum -a 256 -c Hewn.app.zip.sha256`.
