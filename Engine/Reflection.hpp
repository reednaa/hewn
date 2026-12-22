#pragma once
#import <Metal/Metal.h>
#include "Visibility.hpp"

namespace sw {

// A stationary camera sees water through the same gaps in the ground.
// Only the immutable land and editable bed are allowed to occlude this
// query. Moving plants, wildlife and newly removed props cannot uncover
// any water outside the resulting rectangle.
struct ReflectionWindow {
    struct Camera {
        V3 eye;
        V4 right,top,axis;
        int revision;
        bool operator==(const Camera& b)const{
            return simd_equal(eye,b.eye)&&simd_equal(right,b.right)&&simd_equal(top,b.top)&&
                   simd_equal(axis,b.axis)&&revision==b.revision;
        }
    };
    Camera previous{},submitted{};
    id<MTLCommandBuffer> pending=nil;
    id<MTLBuffer> range=nil;
    MTLScissorRect rect{};
    V4 extent{};
    int still=0;
    bool ready=false;

    // The GPU writes four integers. Never stall the rendering thread or
    // reuse the buffer until the submitted command has actually completed.
    bool request(id<MTLCommandBuffer> cmd,const auto& u,int revision){
        Camera camera{u.eye.xyz,u.right,u.top,u.axis,revision};
        if(!(previous==camera)){previous=camera;still=0;ready=false;}
        if(pending&&pending.status>=MTLCommandBufferStatusCompleted){
            if(pending.status==MTLCommandBufferStatusCompleted&&submitted==camera){
                constrain(u.screen.xy,*static_cast<const simd_uint4*>(range.contents));
                ready=true;
            }
            pending=nil;
        }
        if(ready||pending||++still!=4)return false;
        if(!range)range=[cmd.device newBufferWithLength:sizeof(simd_uint4) options:MTLResourceStorageModeShared];
        if(!range)return false;
        *static_cast<simd_uint4*>(range.contents)={UINT32_MAX,UINT32_MAX,0,0};
        pending=cmd;
        submitted=camera;
        return true;
    }
    void constrain(V2 pixels,simd_uint4 bounds){
        if(bounds.x==UINT32_MAX){rect={};return;}
        // The ripple amplitudes in water() are at most half of .026 and
        // .113. Include linear filtering, derivative quads and odd sizes.
        V2 size=simd::floor(pixels*.5f);
        V2 pad=V2{.014f,.057f}*size+2.f;
        V2 lo=simd_max(V2{},simd::floor(simd_make_float2(bounds.x,bounds.y)*size/pixels-pad));
        V2 hi=simd_min(size,simd::ceil(simd_make_float2(bounds.z+1,bounds.w+1)*size/pixels+pad));
        rect={NSUInteger(lo.x),NSUInteger(lo.y),NSUInteger(hi.x-lo.x),NSUInteger(hi.y-lo.y)};
        V2 start=lo*2.f/size-1.f,end=hi*2.f/size-1.f;
        extent=V4{-start.x,end.x,end.y,-start.y}+.02f;
    }
    bool visible()const{return !ready||rect.width;}
    Frustum view(V3 eye,V3 axis,V3 right,V3 top)const{
        return ready&&rect.width?Frustum(eye,axis,right,top,0.f,extent):Frustum(eye,axis,right,top);
    }
};
}
