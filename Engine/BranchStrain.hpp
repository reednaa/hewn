#pragma once
#include "Shaping.hpp"
#include "TreeParts.hpp"

namespace sw {

// The coordinates of a mode are a small rotation at a real woody fork.
// A child inherits the material frame of its parent. Original triangles,
// grain axes and atom addresses always remain in the unloaded frame.
struct BranchStrain {
    using Frame=shaping::Frame;
    // Effective longitudinal modulus of this green, compliant wood in Pa.
    static constexpr float modulus=3.5e9f;
    struct Bend {
        V3 angle{},rate{};
        uint32_t uid=0;
        int limb=-1,parent=-1;
        V3 base{},axis{},pivot{};
        float length=0,inertia=0,stiffness=0,damping=0,inverse=0;
        float section=0,capacity=1;
        // Derived from the current clipped cross sections. Refit,
        // chipping and fresh cracks invalidate this broad phase.
        struct Limit {float eccentricity=0,axial=0,shear=0,bending=0;};
        mutable std::vector<Limit> limits;
        // Only limbs that reached the exact solve need a cache key. The
        // lattice may be shared by both halves of a cut or rebased in a
        // new material frame. Compare its geometry as well as its identity.
        struct SectionLayout {
            std::shared_ptr<const WoodProfile> profile;
            int first,last;
            V3 origin,x,y,z,a,b;
            float pitch,r0,r1;
            uint32_t sides;
            SectionLayout(const WoodGrid& g,const TreeLimb& l):
                profile(g.state.base),first(g.state.first),last(g.state.last),
                origin(g.origin),x(g.x),y(g.y),z(g.z),a(l.a),b(l.b),
                pitch(g.pitch),r0(l.r0),r1(l.r1),sides(l.sides){}
            bool matches(const WoodGrid& g,const TreeLimb& l)const{
                return profile==g.state.base&&first==g.state.first&&last==g.state.last&&
                    pitch==g.pitch&&r0==l.r0&&r1==l.r1&&sides==l.sides&&
                    simd_equal(a,l.a)&&simd_equal(b,l.b)&&simd_equal(origin,g.origin)&&
                    simd_equal(x,g.x)&&simd_equal(y,g.y)&&simd_equal(z,g.z);
            }
        };
        mutable std::shared_ptr<const SectionLayout> layout;
        float subtreeMass=0;
        V3 subtreeCenter{};
        V3 peak{},incident{},prior{};
        float incidentWeight=0,incidentSpan=0;
        Frame deformation{};
    };
    std::vector<Bend> bends;
    std::vector<int> owner;
    uint64_t source=0;
    int index(int limb) const {
        return size_t(limb)<owner.size()?owner[limb]:-1;
    }
    static V3 local(const Frame& f,V3 p) {
        return {simd_dot(f.x,p),simd_dot(f.y,p),simd_dot(f.z,p)};
    }
    static Frame compose(const Frame& parent,const Frame& child) {
        return {parent.point(child.origin),parent.direction(child.x),
                parent.direction(child.y),parent.direction(child.z)};
    }
    V3 axisRate(int limb) const {
        V3 result{};
        for(int i=index(limb);i>=0;i=bends[i].parent){
            auto& b=bends[i];
            result+=b.parent<0?b.rate:bends[b.parent].deformation.direction(b.rate);
        }
        return result;
    }
    Frame frame(const Frame& pose,int limb) const {
        int i=index(limb);
        return i<0?pose:compose(pose,bends[i].deformation);
    }
    V3 velocity(int limb,V3 bodyPoint,bool previous=false) const {
        V3 result{};
        for (int i=index(limb);i>=0;i=bends[i].parent) {
            auto& b=bends[i];
            V3 rate=previous?b.prior:b.rate;
            V3 angular=b.parent<0?rate:bends[b.parent].deformation.direction(rate);
            result+=cross(angular,bodyPoint-b.pivot);
        }
        return result;
    }
    V3 torque(const Bend& b,V3 bodyPoint,V3 bodyForce) const {
        V3 t=cross(bodyPoint-b.pivot,bodyForce);
        if(b.parent>=0)t=local(bends[b.parent].deformation,t);
        return t-b.axis*simd_dot(t,b.axis);
    }
    float inverseMass(int limb,V3 bodyPoint,V3 direction) const {
        float result=0;
        for(int i=index(limb);i>=0;i=bends[i].parent) {
            auto& b=bends[i];
            result+=simd_length_squared(torque(b,bodyPoint,direction))*b.inverse;
        }
        return result;
    }
    void impulse(int limb,V3 bodyPoint,V3 applied) {
        for(int i=index(limb);i>=0;i=bends[i].parent) {
            auto& b=bends[i];
            auto t=torque(b,bodyPoint,applied);
            b.rate+=t*b.inverse;
            b.incident+=t;
            float amount=simd_length(t);
            b.incidentSpan+=amount*std::min(b.length,simd_distance(bodyPoint,b.pivot));
            b.incidentWeight+=amount;
        }
    }
    void begin() {
        for(auto& b:bends) {
            b.incident=b.peak={};
            b.incidentWeight=b.incidentSpan=0;
        }
    }
    // A spring in parallel with a dashpot. Backward Euler places the
    // contact and the resistance in the same effective angular inertia.
    void advance(float h) {
        for(auto& b:bends) {
            auto k=b.stiffness*b.capacity;
            b.inverse=1.f/(b.inertia+h*(b.damping+h*k));
            b.prior=b.rate;
            b.rate=(b.rate*b.inertia-b.angle*(h*k))*b.inverse;
        }
    }
    void finish(float h) {
        for(auto& b:bends) {
            b.angle+=b.rate*h;
            if(simd_length_squared(b.angle)>simd_length_squared(b.peak))b.peak=b.angle;
        }
        refresh();
    }
    float kineticTwice() const {
        float energy=0;
        for(auto& b:bends)energy+=b.inertia*simd_length_squared(b.rate);
        return energy;
    }
    void sleep() {
        for(auto& b:bends)b.rate={};
    }
    void refresh() {
        for (auto& b:bends) {
            Frame parent=b.parent<0?Frame{}:bends[b.parent].deformation;
            b.pivot=parent.point(b.base);
            float theta=simd_length(b.angle);
            if (theta<1.e-9f) {
                b.deformation=parent;
                continue;
            }
            V3 axis=b.angle/theta;
            float c=cosf(theta),s=sinf(theta);
            auto turn=[&](V3 p){return p*c+cross(axis,p)*s+axis*((1-c)*simd_dot(axis,p));};
            Frame rotation{b.base-turn(b.base),turn(X),turn(Y),turn(Z)};
            b.deformation=compose(parent,rotation);
        }
    }
    bool fit(const Mesh& m) {
        auto old=std::move(bends);
        bends.clear();
        owner.assign(m.limbs.size(),-1);
        size_t previous=0;
        for (int i=0;i<int(m.limbs.size());i++) {
            auto& l=m.limbs[i];
            if (l.parent>=i) return false;
            if (l.parent>=0) owner[i]=owner[l.parent];
            if (l.parent>=0&&(l.role==TreeRole::Branch||l.role==TreeRole::Extension)) {
            Bend b;
            b.uid=l.uid;b.limb=i;b.parent=owner[i];b.base=l.a;
            b.length=simd_distance(l.a,l.b);
            if (b.length<=.00001f||l.sides<3||l.r0<=0) return false;
            b.axis=(l.b-l.a)/b.length;
            float delta=tau/l.sides;
            float area=.5f*l.sides*sinf(delta)*sq(l.r0);
            b.section=area*sq(l.r0)*(2.f+cosf(delta))/12.f;
            // Integrate E I(t) [3(1-t)]^2 / L over a polygonal taper.
            // This is the stiffness for an end-loaded cantilever with
            // tip displacement divided by length as its coordinate.
            float u=l.r1/l.r0;
            float taper=(15.f+u*(10.f+u*(6.f+u*(3.f+u))))/105.f;
            b.stiffness=9.f*modulus*b.section*taper/b.length;
            while (previous<old.size()&&old[previous].uid<b.uid) ++previous;
            if (source==m.treeId&&previous<old.size()&&old[previous].uid==b.uid) {
                auto& before=old[previous];
                float fraction=std::min(1.f,b.length/before.length);
                b.angle=before.angle*fraction;b.rate=before.rate*fraction;
                b.peak=before.peak*fraction;
                b.incident=before.incident;
                b.incidentSpan=before.incidentSpan*fraction;
                b.incidentWeight=before.incidentWeight;
                // A local chip or a broken sibling does not invalidate
                // all sections of the same taper. A changed solid on either
                // side, or a cut through the lower bond layer, invalidates
                // that row. A split or a different profile starts cold.
                if(before.layout&&!before.limits.empty()){
                    for(auto& grid:m.grids)if(grid.uid==b.uid&&size_t(grid.ny)==before.limits.size()&&
                            before.layout->matches(grid,l)){
                        b.layout=std::move(before.layout);
                        b.limits=std::move(before.limits);
                        for(int r=1;r<grid.ny;r++)if(grid.state.rows[r-1]||
                           grid.state.rows[r]||grid.bonds.rows[r-1])b.limits[r]={};
                        break;
                    }
                }
            }
            owner[i]=int(bends.size());
            bends.push_back(std::move(b));
            }
            int start=owner[i];
            if(start<0||!l.milligrams())continue;
            // Integrate the entire distal subtree. A large spray or a
            // second fork changes both the mode's mass and its lever arm.
            auto add=[&](V3 p,float kg) {
                for(int j=start;j>=0;j=bends[j].parent) {
                    auto& parent=bends[j];
                    parent.inertia+=kg*simd_distance_squared(p,parent.base);
                    parent.subtreeMass+=kg;
                    parent.subtreeCenter+=p*kg;
                }
            };
            if(l.role==TreeRole::Foliage) {
                float area=0;
                V3 centroid{};
                for(uint32_t k=l.first;k<l.first+l.count;k+=3){
                    V3 a=shaping::xyz(m.v[k]),b=shaping::xyz(m.v[k+1]),c=shaping::xyz(m.v[k+2]);
                    float weight=simd_length(cross(b-a,c-a));
                    area+=weight;
                    centroid+=(a+b+c)*(weight/3.f);
                }
                add(area>0?centroid/area:l.a,l.kilograms());
            } else {
                // Three-point Gauss rule exactly integrates squared radius
                // times squared distance along a straight tapered stem.
                float scale=.003f*l.grams/(sq(l.r0)+l.r0*l.r1+sq(l.r1));
                for(int j=-1;j<=1;j++){
                    float x=.5f+j*.38729833462f;
                    add(blend(l.a,l.b,x),scale*sq(blend(l.r0,l.r1,x))*((j?5.f:8.f)/18.f));
                }
            }
        }
        for(auto& b:bends) {
            if(!(b.inertia>0&&b.stiffness>0&&b.subtreeMass>0))return false;
            b.subtreeCenter/=b.subtreeMass;
            b.damping=.34f*sqrtf(b.inertia*b.stiffness);
            b.inverse=1.f/b.inertia;
        }
        source=m.treeId;
        refresh();
        return true;
    }
};
}
