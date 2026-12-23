#include <metal_stdlib>
using namespace metal;

// Monotone integer encodings of the CPU segment bounds. No contracted
// floating-point arithmetic or flushing of subnormals in the rejection test.
struct Extent { uint4 low, high; };
kernel void contactPairs(device const Extent *current [[buffer(0)]],
                         device const Extent *swept [[buffer(1)]],
                         device uint *masks [[buffer(2)]],
                         constant uint &n [[buffer(3)]],
                         uint2 pos [[thread_position_in_grid]]) {
    Extent a = swept[pos.y];
    uint bits = 0;
    for (uint i = pos.x * 32; i < min(n, (pos.x + 1) * 32); ++i) {
        Extent b = current[i];
        if (all(a.low.xyz <= b.high.xyz) && all(b.low.xyz <= a.high.xyz))
            bits |= 1u << (i & 31);
    }
    masks[pos.y * ((n + 31) / 32) + pos.x] = bits;
}
