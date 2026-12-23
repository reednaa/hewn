# Creature concepts

These are proposed tests for the [body simulation](Body.md).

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
