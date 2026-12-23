#include <metal_stdlib>
using namespace metal;

struct Point { packed_float3 p; uint tint; packed_float3 n; uint material; };
struct Run { float3 origin, x, y, z; uint4 range; };
struct Vertex { packed_float3 p; uint tint, normal, attrs; };

kernel void livingHeads(device const Point *points [[buffer(0)]],
                        device const Run *poses [[buffer(1)]],
                        device Vertex *output [[buffer(2)]],
                        uint2 tid [[thread_position_in_grid]]) {
    Run r = poses[tid.y];
    for (uint k = tid.x; k < r.range.y; k += 32) {
        Point v = points[r.range.x + k];
        float3 p = fma(r.z, float3(v.p.z), fma(r.y, float3(v.p.y), fma(r.x, float3(v.p.x), r.origin)));
        float3 n = fma(r.z, float3(v.n.z), fma(r.y, float3(v.n.y), r.x * v.n.x));
        uint3 u = uint3(fma(n, float3(127), float3(127.5))) & 255u;
        output[r.range.z + k] = {packed_float3(p), v.tint, u.x | (u.y << 8) | (u.z << 16), v.material};
    }
}
