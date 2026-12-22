# Crossing a natural sill

A fork on a fallen pole caught the player after a window became a second gate. The original search considered the height of each branch endpoint above the earth directly beneath it. On a slope the walker's feet can be lower.

The seat search checks every woody span crossing the aisle. It compares the branch height to the grade on both sides of the walker's path. It rolls the pole intact, then tries reversing it or moving its surplus length along the bearings if needed. Branches and collision triangles stay on the original specimen.

Run the check from the project root.

```sh
mkdir -p build/housing
xcrun clang++ -std=c++20 -O3 -IEngine Trials/Housing/Sill.cpp -o build/housing/sill-trial
./build/housing/sill-trial
```

The trial checks each naturally available pole on both sides of the starting site in all three landscapes. Sampling only the local soil under each branch cleared 189 of 192 crossings. Sampling across the player's path cleared all 192. This checks the sill geometry in isolation. Tests/Housing.cpp and Tests/Field.cpp cover actual gathering, fitting and entry.
