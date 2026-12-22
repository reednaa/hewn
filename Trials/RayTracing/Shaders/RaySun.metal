#if SUN_MODE
#include <metal_raytracing>
using namespace metal::raytracing;

kernel void gatherPositions(uint i [[thread_position_in_grid]],
    device const Vertex* objects [[buffer(0)]],constant U& u [[buffer(1)]],
    device const float2* supports [[buffer(2)]],device const float* retained [[buffer(3)]],
    device const Stem* stems [[buffer(4)]],device const uint* indices [[buffer(5)]],
    device packed_float3* positions [[buffer(6)]],constant uint& n [[buffer(7)]]){
    if(i<n){
        positions[i]=anchored(objects[indices[i]],supports);
    }else{
        uint index=indices[n+(i-n)/18];
        device const Stem& stem=stems[index];
        positions[i]=bladePoint(stem,(i-n)%18,retained[index],u.paint.z,supports[stem.cell].x).p;
    }
}

float solarRay(float3 p,float3 direction,float limit,instance_acceleration_structure scene){
    intersector<triangle_data,instancing> tracer;
    tracer.assume_geometry_type(geometry_type::triangle);
    tracer.accept_any_intersection(true);
    ray r(p,direction,.0025f,limit);
    auto hit=tracer.intersect(r,scene,0xff);
    return hit.type==intersection_type::none?1.f:0.f;
}
#endif
