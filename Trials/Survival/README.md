# Material identity and timber contact

A harvested object keeps its own mesh, mass, source identity and, where applicable, constituent objects. A recipe selects individual materials in the player's preferred order. A failed craft leaves that order and all ownership unchanged. Counts describe the contents of a stock. They never supply missing material.

## Following a tree through a fall

1. Trace an axe edge into a wood limb. Its exposed cut faces, surviving bonds and released chips record the same material removed by the swing.
2. Fit mass and inertia to the surviving geometry. Undamaged tapered stems use their polygonal sections. Damaged stems use signed tetrahedra from the current surface. A leaf spray contributes the area moments of its own triangles.
3. Use the remaining fibres to constrain motion around their actual attachment. Gravity, the mass distribution, applied impulses and the changing fibre resistance determine rotation. Once free, the body carries its velocity and angular momentum forward.
4. Clip bark faces against the projected footprints of rendered stone triangles. A sharp stone can meet the middle of a face while every bark vertex clears the rock. The solver records the contacting limb, its local material point, the world contact, normal impulse and normal work for each surface type.
5. Refit after a fracture. Preserve velocity at each new centre of mass, including the contribution from rotation. When collecting a branch, change its coordinate frame and retain its original material.

The support query follows the terrain and exposed stone surfaces. Its vertical projection cannot distinguish traversable space beneath an overhang. Chips use a lighter corner contact approximation. The solver does not model a general pile of mutually colliding rigid bodies.

## Reproduce the checks

From the repository root on macOS, run

```sh
make build/survival-check build/storage-check build/dynamics-check build/debris-check build/forest-check
./build/survival-check
./build/storage-check
./build/dynamics-check
./build/debris-check
./build/forest-check
```

The survival checks start empty in all three landscapes and account for the materials in every recipe and six shelter parts. Storage checks move individual specimens through baskets and reject transfers beyond capacity. The dynamics suite exercises an asymmetric hinge, high spin, off-centre impulse work and seventy-two randomized drops onto irregular stones. It independently samples triangle interiors to measure penetration. The forest checks use the crafted edge and verify that detached sprays and wood chips retain their mass and identity through landing and pickup.
