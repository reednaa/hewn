#pragma once
#include "BranchStrain.hpp"

namespace sw {
class TimberDynamics;

// A narrow phase query carries the two actual tapered limb axes, and
// enough information to deliver the opposite impulse to a second body.
struct TimberNeighbor {
    struct Axis {
        V3 a{},b{};
        float start=0,end=0;
        int limb=-1;
        V3 at(float t) const {return blend(a,b,t);}
        float radius(float t) const {return blend(start,end,t);}
        Axis world(const shaping::Frame& pose) const {
            return {pose.point(a),pose.point(b),start,end,limb};
        }
    } own,peer;
    TimberDynamics* motion=nullptr;
    shaping::Frame pose{};
    bool resting=false;
    int body=-1;

    static V2 closest(const Axis& a,const Axis& b) {
        V3 u=a.b-a.a,v=b.b-b.a,w=a.a-b.a;
        float aa=simd_dot(u,u),bb=simd_dot(u,v),cc=simd_dot(v,v);
        float d=simd_dot(u,w),e=simd_dot(v,w);
        float determinant=aa*cc-bb*bb;
        float s=determinant>aa*cc*1.e-6f?saturate((bb*e-cc*d)/determinant):.5f;
        float t=saturate((bb*s+e)/cc);
        return {saturate((bb*t-d)/aa),t};
    }
};
}
