#pragma once
#include "Forest.hpp"
#include "Plants.hpp"

namespace sw::windfall {

// Generate old storm debris with the same pine and the same junction cut
// as a living tree. The neighbouring standing trees grow independently.
// The entire bough, its grain and its needles remain one physical object.
struct Spray {
    treeparts::Frame frame;
    V3 forward,side;
    std::vector<V3> needles;
    bool describe(const Mesh& m){
        frame=treeparts::frame(m);
        auto& s=frame.size;
        if(s.length<.76f||s.length>1.68f||s.diameter>.134f||frame.grams>6300)return false;
        forward=unit(up(s.b.xz-s.a.xz,0));
        side=cross(forward,Y);
        float lo=0,hi=0;
        for(auto& l:m.limbs)if(l.role==TreeRole::Foliage){
            for(uint32_t k=l.first;k<l.first+l.count;k++){
                V3 p=treeparts::point(m.v[k]);
                // Leave enough exposed stem to aim at and pick up.
                if(simd_dot(p-s.a,forward)<.16f)return false;
                float x=simd_dot(p-s.b,side);
                lo=std::min(lo,x);hi=std::max(hi,x);
                if(std::none_of(needles.begin(),needles.end(),[&](V3 q){
                    return simd_distance_squared(p,q)<.0001f;
                }))needles.push_back(p);
            }
        }
        return hi-lo>1.04f&&hi-lo<1.77f;
    }
};

// Roll the branch onto its broken end and the low side of the spray.
// Sample actual needles along the slope. Only the rigid pose changes.
template<class W>
bool settle(const W& w,Downwood& body,const Spray& spray,V2 mid,V3 direction){
    auto& s=spray.frame.size;
    float half=simd_distance(s.a.xz,s.b.xz)*.5f;
    V2 a=mid-direction.xz*half,b=mid+direction.xz*half;
    float ground=w.ground(a.x,a.y),rise=w.ground(b.x,b.y)-ground;
    if(ground<.35f||fabsf(rise)>half*1.25f)return false;
    V3 base=up(a,ground+.91f*body.shape.limbs.front().r0);
    V3 side=cross(direction,Y);
    float pitch=atan2f(rise,2*half);
    for(int i=0;i<4;++i){
        V3 run=direction*cosf(pitch)+Y*sinf(pitch);
        V3 normal=cross(side,run);
        auto rotate=[&](V3 p){
            return run*simd_dot(p,spray.forward)+normal*p.y+side*simd_dot(p,spray.side);
        };
        body.pose={base-rotate(s.a),rotate(X),rotate(Y),rotate(Z)};
        body.pose.origin.y-=body.clearance(w,body.pose);
        float lowest=INFINITY,lever=0;
        for(V3 needle:spray.needles){
            V3 p=body.pose.point(needle);
            float d=p.y-w.ground(p.x,p.z);
            if(d<lowest){lowest=d;lever=simd_dot(p-base,direction);}
        }
        if(lowest>=-.081f&&lowest<=.025f){
            V3 root=body.pose.point(s.a),hit;
            if(root.y-base.y>.07f)return false;
            auto& stem=body.shape.limbs.front();
            V3 grip=body.pose.point(blend(stem.a,stem.b,.38f));
            return !w.rockIndex.trace(w.props,grip+Y*1.61f,grip,hit);
        }
        pitch-=std::clamp((lowest+.025f)/std::max(.42f,lever),-.26f,.26f);
    }
    return false;
}

struct Site {
    V2 handle,tip;
    V2 middle()const{return .5f*(handle+tip);}
};

template<class W>
bool clear(const W& w,V2 p,float margin){
    for(auto& t:w.trunks)if(simd_distance_squared(p,t.p)<sq(t.radius+margin))return false;
    for(auto& n:w.survival.nodes){
        V2 d=p-n.p.xz;
        float radius=n.radius();
        if(n.item()==Item::Log){
            float half=.5f*n.objects.front()->length;
            d-=n.axis*std::clamp(simd_dot(d,n.axis),-half,half);
            // The axis already accounts for the length of a fallen log.
            radius=.26f;
        }
        if(simd_length_squared(d)<sq(radius+margin))return false;
    }
    return true;
}

template<class W>
bool openSite(const W& w,V2 p,const std::vector<Site>& placed){
    if(fabsf(p.x)>16.48f||p.y<2.12f||p.y>20.44f)return false;
    if(fabsf(p.x)<5.5f||fabsf(p.x-w.path(p.y))<5.93f)return false;
    for(auto& other:placed)if(simd_distance_squared(p,other.middle())<sq(1.76f))return false;
    return clear(w,p,.54f);
}
}

namespace sw {
template<class W>
void populateWindfall(W& w){
    const auto& trees=w.forest.trees;
    if(w.study||trees.empty())return;
    RNG growth{0x84abf9u+uint32_t(w.scene)},site{0xd9aba8u+uint32_t(w.scene)};
    constexpr int target=32;
    std::vector<windfall::Site> placed;
    for(int i=0;i<24&&placed.size()<target;++i){
        Mesh pinewood;
        treeparts::record(pinewood,specimenId(0x370000u+w.scene,i));
        C tint=mixColor(0x336046,w.scene==1?0xc28335:0x92a13f,growth.range(.18f,.68f));
        pine(pinewood,growth,{},growth.range(5.13f,6.94f),tint,1);
        for(int j=int(pinewood.limbs.size())-1;j>0&&placed.size()<target;--j){
            if(pinewood.limbs[j].role!=TreeRole::Branch)continue;
            Downwood body;
            auto joint=treeparts::cutAt(pinewood,j,0);
            if(!treeparts::split(pinewood,joint,body.shape))continue;
            windfall::Spray spray;
            if(!spray.describe(body.shape))continue;
            for(int attempt=0;attempt<220;++attempt){
                auto& parent=trees[site.pick(int(trees.size()))];
                V2 p=parent.base.xz+radial(site.f()*tau).xz*site.range(1.63f,3.86f);
                if(!windfall::openSite(w,p,placed))continue;
                if(!windfall::settle(w,body,spray,p,radial(site.f()*tau)))continue;
                auto& measure=spray.frame.size;
                windfall::Site area{body.pose.point(measure.a).xz,body.pose.point(measure.b).xz};
                if(!windfall::clear(w,area.handle,.24f)||!windfall::clear(w,area.tip,.64f))continue;
                if(std::any_of(placed.begin(),placed.end(),[&](auto& other){
                    return simd_distance_squared(area.tip,other.tip)<sq(1.46f)||
                           simd_distance_squared(area.handle,other.tip)<sq(.91f)||
                           simd_distance_squared(area.tip,other.handle)<sq(.91f);
                }))continue;
                body.grams=spray.frame.grams;
                body.id=specimenId(body.shape.treeId,body.shape.limbs.front().uid);
                body.resting=true;
                w.forest.wood.push_back(std::move(body));
                placed.push_back(area);
                break;
            }
        }
    }
}
}
