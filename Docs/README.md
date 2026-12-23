# Hewn design and trials

[Play and build Hewn](../README.md) · [Engine architecture](../ARCHITECTURE.md)

## Design

| Topic | Where to start |
| --- | --- |
| [Design principles](Design.md) | How material bonds, tools and recipes shape progression |
| [The world](World.md) | The playable valley, seed generation and ideas for larger regions |
| [The player’s body](Body.md) | The archery practices and how an injury affects movement and grip |
| [Creature concepts](Creatures.md) | Proposed experiments with other bodies and controllers |
| [Reference notes](References.md) | External sources on anatomy, movement and game design |

## Experiments

Open the [crafting study](../Trials/Crafting/index.html) or [forearm study](../Trials/Body/Forearm.html) locally in a browser. Each is a standalone prototype.

| Area | Reports and reproduction steps |
| --- | --- |
| Materials and construction | [Cell resolution](../Trials/FineMatter/README.md), [timber contact](../Trials/Survival/README.md), [building on uneven ground](../Trials/Housing/README.md) |
| Landscape | [Valley starts](../Trials/Landscape/README.md), [plants](../Trials/Growth/README.md), [soil impact](../Trials/Contact/README.md) |
| Rendering | [Display and controls](../Trials/Display/README.md), [sunlight comparison](../Trials/RayTracing/README.md), [frame timing](../Trials/Performance/FrameRate.md) |
| Performance | [Simulation scheduling](../Trials/Performance/adaptive.md), [physics](../Trials/Performance/Physics.md), [valley](../Trials/Performance/Valley.md), [Rust port](../Trials/Performance/Rust.md) |

## Historical material

The [earlier repository snapshot](https://github.com/reednaa/hewn/tree/6795c0eb3d85614fd0098f2b7d6ee735a9929892) contains the original exploration brief, unused screenshots and raw performance captures. To inspect a particular file locally, run `git show 6795c0e:EXPLORATION.md` or substitute its path.
