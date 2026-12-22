#pragma once
#include "ForageShapes.hpp"

namespace sw {

// A node groups neighbouring objects for targeting. The stock itself is the
// source of truth. Its count, material name and geometry are all derived.
struct Resource {
    V3 p{};
    Stock objects;
    Item tool=Item::Count;
    uint32_t seed=0;
    bool dropped=false;
    V2 axis{};
    bool posed=false;
    shaping::Frame settled{}; // Relative to the floor after actual contact

    int count() const {return int(objects.size());}
    Item item() const {return objects.empty()?Item::Count:objects.front()->item;}
    bool solid() const {return tool==Item::Pick||item()==Item::Log;}
    float radius() const {
        if (item()==Item::Log) return .5f*objects.front()->length+.082f;
        if (tool==Item::Pick) return .324f;
        if (item()==Item::Stick) return .421f;
        return .223f;
    }
    float aimHeight() const {
        if (!dropped&&item()==Item::Fibre) return .402f;
        if (item()==Item::Log) return .83f*objects.front()->diameter;
        if (item()==Item::Stone) return tool==Item::Pick?.034f:.056f;
        return .078f;
    }
};

namespace forage {
// Pose jitter depends on this particular plant or stone. Depleting part of
// a cluster cannot rearrange the survivors or grow a replacement.
inline shaping::Frame restingFrame(const Resource& r,const Artifact& a,V2 slope) {
    if(r.posed){auto frame=r.settled;frame.origin+=r.p;return frame;}
    uint32_t rank=a.seed&31u;
    RNG random{hash32(a.seed^r.seed)};
    float theta=tau*(float(r.seed&255u)/255.f)+2.4f*rank;
    V2 offset{};
    V2 direction=radial(theta).xz;
    if (r.dropped) {
        if (r.seed&1u) offset=random.disk()*.136f;
        if (simd_length_squared(r.axis)>.01f) direction=r.axis;
    } else if (a.item==Item::Fibre) {
        offset=direction*random.range(.046f,.163f);
        V3 base=r.p+up(offset,simd_dot(slope,offset)-.011f);
        V3 y=unit(up(direction*random.range(.075f,.25f),1.f));
        return shaping::along(base+y*(.5f*a.length),y,up(direction,0.f));
    } else if (a.item==Item::Stick) {
        float phase=tau*float(r.seed&255u)/255.f;
        direction=radial(phase+random.range(-.46f,.46f)+(rank%4==3?.724f:0)).xz;
        offset=V2{-direction.y,direction.x}*(float(rank%4)-1.5f)*.081f+
               direction*random.range(-.085f,.085f);
    } else if (a.item==Item::Stone) {
        if (rank) offset=direction*((r.tool==Item::Pick?.085f:.081f)*sqrtf(float(rank)));
    } else if (a.item==Item::Log) {
        direction=r.axis;
    }
    if (simd_length_squared(direction)<.001f) direction={1,0};

    V3 origin=r.p+up(offset,simd_dot(slope,offset));
    V3 n=unit(V3{-slope.x,1,-slope.y});
    V3 tangent=unit(up(direction,simd_dot(direction,slope)));
    V3 side=unit(cross(tangent,n));
    shaping::Frame frame{origin,side,tangent,n};
    if (a.item==Item::Stone) {
        V3 axis=unit(n*random.range(.27f,1.36f)+tangent);
        frame=shaping::along(origin,axis,side);
    }
    // Seat the lowest actual vertex on the support plane. A buried nodule
    // stays partly embedded until the player frees that same stone.
    float low=INFINITY;
    for (const auto& v:a.shape.v) {
        V3 q=frame.direction(shaping::xyz(v));
        low=std::min(low,q.y-simd_dot(q.xz,slope));
    }
    frame.origin.y-=low*(r.tool==Item::Pick?.31f:1.f);
    if (a.item==Item::Stick&&!r.dropped) frame.origin.y+=(rank%4)*.009f;
    return frame;
}
}

inline void resourceMesh(Mesh& g,const Resource& node,V2 slope) {
    for (const auto& object:node.objects) {
        size_t start=g.v.size();
        auto frame=forage::restingFrame(node,*object,slope);
        shaping::rigid(g,object->shape,frame);
        if (node.dropped||object->item!=Item::Fibre) continue;
        for (size_t i=start;i<g.v.size();i++) {
            auto& v=g.v[i];
            float t=object->shape.v[i-start].y/object->length+.5f;
            v.attrs=wind(Material(v.attrs&255),.66f*smooth(0.f,.91f,t));
        }
    }
}
}
