# Subw

A first-person survival prototype for Apple Silicon. The ordinary start puts you in a wild cove with empty hands. Explore the river and tarn too. The near-term goal is to gather, make tools and put a roof over your head while keeping every particular component identifiable.

[Watch grass and leaves in motion](Output/Field/Growth.mp4) · [Step through the simulation](Output/Field/Growth.html) · [Cove](Output/Field/Meadow.png) · [Low pine](Output/Field/LowPine.png) · [Autumn river](Output/Field/Amber.png) · [Tarn](Output/Field/Dusk.png)

[Watch the 43-second contact study](Output/Field/Contact.mp4) · [Compare the fresh and chipped axe](Output/Field/Flint.mp4) · [Scrub the soil impact](Output/Field/Ground.html) · [Inspect the shelter](Output/Field/Shelter.png) · [See a cut section in a footing](Output/Field/Timber.png)

## Play

Double-click [Subw.app](Output/Subw.app) in Finder on an Apple Silicon Mac running macOS 14 or later. You can also unpack [Subw.app.zip](Output/Subw.app.zip) and move the app anywhere. The app is signed locally and includes its shaders and practice starts. The [complete grass and leaf kit](Output/Subw-Field-11.zip) adds the film, an offline frame viewer, stills and an example recipe file. Unpack it and open `Field/Growth.html` in a browser to step through a cut.

You start empty-handed in the cove. **Click** to capture the mouse and use **WASD** to move. Press **E** to gather, **I** for inventory, **P** for the [workshop](Output/Field/Workshop.png), **B** for free building and **H** for field notes. Press **Esc** to release the pointer and use the menu bar.

### Try a tool immediately

Choose a scene from the **Practice** menu. Click once in the window to capture the mouse, then click again to swing.

| Practice menu | What to try |
| --- | --- |
| Fell a Pine | Strike the trunk with the axe, then move around it to reach the remaining wood. |
| Chip a Boulder | Hold **Control** for a moment to crouch, then swing the axe at the rock. |
| Cut Wood with a Pick | See how the point cuts into a pine. |
| Break a Shelter Post | Strike the near corner post and step away from the frame. |
| Brush a Low Pine | Walk into the leaves, back away, then click to cut through the moving bough. |
| Cut Meadow Grass | Hold **Control** to crouch, swing low, then walk through the loose clippings. |
| Mower Sandbox | Click or press **Space** to power the blades. Walk with **W**. Use **[** to lower the blade and **]** to raise it. |

Use **Practice → Restart Current Practice** for a fresh attempt or **Practice → Return to Survival** to pick up where you left off. Each practice keeps its own progress and saves. Powered equipment stays in the sandbox.

### Try the meadow

Follow a flower as the wind blows. Step across it, walk back and look at which blades spring back. Run and land in the same place for a heavier imprint. Cut through the stem and follow the head as it falls. Loose clippings can move again underfoot or meet another edge. In the mower trial, take a second pass at the same height and then lower the blade. Only material that crosses the rotor can be cut.

Press **8** to visit the autumn river. Look down as you walk through the fallen leaves. Each leaf keeps its shape and location when you kick it and walk away. [Grass and leaf checks](Trials/Growth/README.md) explain what the engine tracks and which approximations remain.

### Moving and saving

Hold **Shift** to run, **Control** to crouch and press **Space** to jump. Press **7**, **8** or **9** to switch landscapes. Switching keeps the previous landscape in memory until you quit.

**Save before quitting.** Use **⌘S** to save the current landscape. To restore it, select the same mode and landscape and press **⌘O**. The function keys **F5** and **F9** also save and load. World saves go in `~/Library/Application Support/Subw/Saves/v12`. The personal recipe library lives alongside that folder in `Saves/Library.subwrecipes`. The command-line build uses `Saves` in its working directory unless you pass `--save-dir`.

The earlier [Field Study 09 kit](Output/Subw-Field-09.zip) includes the film, interactive replay and four optional command launchers. Keep those launchers beside their matching app and Field directory. The [0.9.1 game checks](Trials/Performance/player-091.txt) cover the practice menu. Current workshop tests cover [material work and free construction](Tests/Workshop.cpp) and [library sharing](Tests/Recipes.mm). See the [contact study](Trials/Contact/README.md) for CPU timings.

## From two stones to a sharpened stick

1. Gather fallen sticks, stones and flax with **E**. Press **P**. Choose **Knap stone** with the arrow keys or click its name. Press **L** to follow it. The gold line shows the cut. Drag over the stone to change it, or try the suggested angle first. Press **Enter** to strike.
2. Inspect both pieces with **[ ]**. Each is still stone. Whether it can scrape wood depends on the edge left by the break. A light blow might only start a crack. Strike again in the same place to extend it. **Shift+E** picks up a settled chip from a world impact.
3. Choose **Sharpened stake** and press **L**. Watch the tip measurement while you press **Enter** for each pass. **Shift+Enter** repeats consecutive scrapes or grinds on the same piece with the same tool. It stops for a missed cut, an incomplete step, a change of tool or after 32 passes.
4. With the finished stick selected, press **K** to capture its history and **S** to save the design. That history can include how you made the edge. Choose **Thrust** with **Q**, mark a grip near the base with **Shift+click**, then press **E** to equip. Click in the world to use it.

For an axe, follow **Cord** to twist two fibres. Follow **Single edge hatchet** with a stick, a sharp stone and the cord. Move the stone close to the end of the stick. The fit depends on the actual gap, radius and cord length. Choose **Swing** and equip it. A hard blow can loosen the binding. Use **U** in the inventory to unlash a joint and recover its parts.

## Design and share

In the workshop, **X** starts a new draft and clears the active guide. Physical changes stay in the world. Make a mock-up before gathering, or work directly on objects and learn the result with **K**. In Place or Hinge mode, **K** captures nearby construction, including recorded work on the materials. Save a draft before you leave the landscape. A world save keeps guide progress and the last 512 recorded operations.

| Workshop controls | Action |
| --- | --- |
| **[ ]** or **Shift+[ ]** | Choose a target or second piece |
| **O** or **Shift+O** | Cycle operations in either direction |
| **N**, **M** | Cycle through stand-ins for the target and tool |
| **C**, **Shift+C** | Set target or tool dimensions in metres, fractional tolerance and the finished tip goal in mm. Zero skips a dimension or goal. |
| Left drag, right drag, wheel | Aim or position, orbit the view, zoom |
| **R T Y**, **← →** | Rotate on three axes and change depth. Shift reverses rotation or takes larger depth steps. |
| **+ −**, **J** | Set effort or the number of fibres in a weave. J picks a cut side or seats a placed part on the ground. |
| **G+click**, **Q**, **E** | Set grip, choose swing, thrust, scrape, scoop or draw, then equip |
| **A**, **I**, **Backspace** | Append the current step, insert the selected recipe, or return to the previous draft step |
| **V**, **Shift+V** | Link the previous output to the target or tool |
| **F**, **↑ ↓**, **L**, **D** | Search, select, follow, or edit a copy of a design |
| **S**, **K** | Save including the current step, or learn from the selected object |
| **P**, **Esc** | Return to inventory or leave the workshop |

### Sketch a recipe before gathering

For a two-step cutting tool, press **X** and leave the first operation on **Strike**. Use **N** and **M** to cycle to stone stand-ins, then aim the cut and press **A**. Press **O** until you reach **Bind**. Change the target to a stick and use **Shift+V** to put the earlier stone result in the tool slot. Drag the edge into contact, mark the grip and press **S**. When you follow it, bring two stones, a stick and a cord. To include making the cord in the same design, insert the **Cord** recipe with **I** before appending the strike. **Enter** always works on real stock.

### Share a design or library

**S** records the name, author, collection and description. Keep a variant or add a revision to a personal design. A saved recipe becomes available in every landscape. Use the Mac **Recipes** menu to export the selected design, its collection or your entire library. A portable `.subwrecipes` file includes the referenced designs. It contains instructions and metadata. Recipients gather their own materials.

Try **Recipes → Import** with [Camp.subwrecipes](Output/Field/Camp.subwrecipes). Check the preview and confirm the import. On level ground with two sticks and two fibres, select **Pivoting crossbar**, press **L** and apply each of the three steps. Press **Esc**, aim at the arm and press **E** to pivot it. Importing the same file again skips duplicates. Conflicting designs get variants and their callers follow the imported versions.

## Field guides and equipment

**I** or **Tab** opens the inventory. Switch sides with **Q**. Choose a field guide with **Enter** to open it in the workshop. Choose an object to inspect it. Cycle specimens with **[ ]**. Rotate with **R** or drag. **X** drops selected stock. The following guides use particular arrangements of parts.

| Work | Materials |
| --- | --- |
| Axe | 1 stick, 2 stone pieces, 1 cord |
| Bow | 2 springy sticks, 2 cords |
| 3 arrows | 1 suitable stick, 1 stone piece, 1 cord |
| Pick | 2 sticks, 3 stone pieces, 2 cords |
| Spade | 2 sticks, 2 stone pieces, 2 cords |
| Frame pack, 8 to 26 kg capacity | 2 sticks, 6 fibres, 2 cords |
| Basket | 4 sticks, 8 fibres, 2 cords |

Use **1** for hands, **2** for the guided axe, **3** for the pick, **4** for the bow and **5** for the spade. Hold left mouse to draw and release to shoot. Right click cancels. **E** recovers arrows. A thin pointed shaft can serve as a projectile when the arrows run out. With the spade, aim down and click to dig. Hold right mouse to pour or add Shift to throw.

**C** opens the basket guide. Apply it on dry ground. **E** opens a basket. Double-click or press Enter to transfer an object. Shift transfers the group. **X** dismantles an empty basket.

## Try the physics

- Swing the axe into exposed rock and inspect the same tool in your pack. The edge can lose material and the rock keeps the cavity. Unlash the axe and the individual stone pieces retain their scars.
- Try the pick on a trunk or a fitted post. Aim a low swing through grass. The moving edge can cut grass before the first solid contact stops the tool.
- **G** throws the equipped object. With empty hands it selects a carried stone. In the inventory, select a carried object and press **G** to throw that particular one. Long objects need space to clear the hand.
- Strike a support after building. A failed joint can release a wall or roof. Use a tool on a basket to spill its contents. Keep clear of the fall.

The [ground replay](Output/Field/Ground.html) opens locally. A [still view](Output/Field/Ground.png) shows the final footprint. Choose **Stone impact** to see where the crown hit. Step through the next frames with the slider to see where displaced earth accumulated.

## Build a shelter

Press **B** and choose a carried piece with **Q**. For long timber, haul a section with **E**. Aim, adjust distance with the wheel, rotate with **R T Y**, then click to place. **H** switches between a fixed joint and a hinge. Grounded members seat on the terrain. For an elevated piece or hinge, bring it close to a fixed support and have a cord ready. **X** recovers the member you aim at. Unsupported work can fall. **B** or right mouse leaves build mode. Aim at a hinged member and press **E** to swing it.

For a compact example, use the **A-frame shelter** guide on level ground. The first placement fixes the site ahead of you. Bring one long log at a time and reopen **P** to continue. Twelve alternating rafters form the roof. The Sheltered indicator checks overhead coverage. To weave a screen, choose two wooden rails, drag to set the gap and use **+ −** to set the number of fibres. The finished assembly can itself become a wall, door or roof piece.

## Build and inspect

Use the Xcode command line tools and macOS frameworks. The engine generates its own geometry. Blender and an MCP connection are optional.

```sh
make -j4 app
make package
make play
make practice
make -j4 test
make bench
make recipe-example
./build/subw --shot workshop --hud --png build/workshop.png
./build/subw --tools
./build/subw --shot cutaway --window-test 430 --hud --fps 60 --report build/live.csv
```

Run launch commands individually. The tools sandbox exposes a test mower with **G** and a shovel with **F**. Space toggles mower power. **K** cycles anti-aliasing, **J** toggles the overlay and **T** toggles the camera tour. Run `bash Trials/Growth/Film.sh` with FFmpeg for the vegetation recording. Run `bash Scripts/Film.sh` with FFmpeg to reproduce the silent slow-motion film. Run `sh Trials/Contact/build.sh` with Node installed to rebuild the interactive map. [Replay and practice checks](Trials/Contact/README.md) explain how to test the recordings and regenerate the starts.

This is a local experimental build. Version 0.11.0 uses save format 12. Start a fresh world. Earlier saves stay separate and have no conversion path. The first-person build uses the same simulation as the captures. Food, exposure, continuous structural loading, automation and multiplayer remain future work. See [Design](DESIGN.md) and [Architecture](ARCHITECTURE.md) for the physical rules and current approximations. The [resolution tests](Trials/FineMatter/README.md) cover local wood and stone down to 4 mm in play and experimental wood down to 1.25 mm.
