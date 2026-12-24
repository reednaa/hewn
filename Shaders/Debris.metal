// The host submits the whole moving mesh or the appended part of a settled
// mesh. Bound groups of 32 triangles and keep their original triangle order.
constant uint debrisBlock=96;
constant uint debrisThreads=512;
struct ChipBounds { float3 center,radius; };
struct ChipView { float3 eye; float4 x,y,z; float offset,meadow; };
struct ChipDraw { uint count,instances,first; int base; uint instance; };
kernel void boundChips(device const Vertex* vertices [[buffer(0)]],
                       device ChipBounds* boxes [[buffer(1)]],
                       constant uint2& range [[buffer(2)]],
                       uint threadId [[thread_position_in_grid]],
                       uint lane [[thread_index_in_simdgroup]]){
    uint block=range.x+threadId/32;
    uint first=block*debrisBlock;
    if(first>=range.y)return;
    float3 low=float3(INFINITY),high=-low;
    bool displaced=false,rooted=true;
    for(uint k=0;k<3;k++){
        uint index=min(first+lane+k*32,range.y-1);
        float3 p=vertices[index].p;
        uint attrs=vertices[index].attrs;
        rooted&=(attrs&255)==Petal&&vertices[index].albedo>>24;
        displaced|=(!(vertices[index].normal>>31)&&(attrs&255)!=Finish&&(attrs>>16)!=0)||(attrs&255)==Wheel;
        low=min(low,p);
        high=max(high,p);
    }
    // Support offsets and axle rotation are evaluated in geometry().
    // Retain the entire block when its rest coordinates are insufficient.
    if(simd_any(displaced)){low=float3(-1.e6);high=-low;}
    low=simd_min(low);
    high=simd_max(high);
    // A negative width marks a block of nothing but standing flowers.
    rooted=simd_all(rooted);
    if(lane==0)boxes[block]={(low+high)*.5f,((high-low)*.5f+.082f)*float3(rooted?-1.f:1.f,1.f,1.f)};
}

kernel void compactChips(device const ChipBounds* boxes [[buffer(0)]],
                         device ushort4* indices [[buffer(1)]],
                         device ChipDraw* draws [[buffer(2)]],
                         constant ChipView* views [[buffer(3)]],
                         constant uint& count [[buffer(4)]],
                         uint2 block [[thread_position_in_grid]],
                         uint2 group [[threadgroup_position_in_grid]],
                         uint2 groups [[threadgroups_per_grid]],
                         uint warp [[simdgroup_index_in_threadgroup]],
                         uint lane [[thread_index_in_simdgroup]]){
    uint start=block.x*debrisBlock;
    uint visible=0;
    if(start<count){
        constant auto& view=views[block.y];
        auto box=boxes[block.x];
        float3 center=box.center-view.eye,r=abs(box.radius);
        float4 distance=view.x*center.x+view.y*center.y+view.z*center.z;
        float4 radius=abs(view.x)*r.x+abs(view.y)*r.y+abs(view.z)*r.z;
        visible=all(distance+radius>=-view.offset);
        if(box.radius.x<0.f&&length(max(abs(center.xz)-r.xz,0.f))>view.meadow)visible=0;
    }
    uint offset=simd_prefix_exclusive_sum(visible);
    uint n=simd_sum(visible);
    threadgroup uint spans[16];
    if(lane==0)spans[warp]=n;
    threadgroup_barrier(mem_flags::mem_threadgroup);
    if(warp==0){
        uint size=lane<16?spans[lane]:0;
        uint base=simd_prefix_exclusive_sum(size);
        if(lane<16)spans[lane]=base;
    }
    threadgroup_barrier(mem_flags::mem_threadgroup);
    uint at=(spans[warp]+offset)*debrisBlock;
    uint id=group.x+group.y*groups.x;
    uint capacity=debrisBlock*debrisThreads,first=id*capacity;
    if(visible){
        ushort4 v=ushort(start%capacity)+ushort4(0,1,2,3);
        for(uint j=0;j<debrisBlock/4;j++,v+=4)
            indices[(first+at)/4+j]=v;
    }
    // Only the last active lane may own an incomplete block.
    if(start<count&&((lane==31&&warp==15)||start+debrisBlock>=count)){
        uint used=at+(visible?min(count-start,debrisBlock):0);
        draws[id]={used,1,first,int(group.x*capacity),0};
    }
}
