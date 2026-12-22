#pragma once
#include "ResourceMesh.hpp"

namespace sw::forage {

template<class W>
inline float floor(const W& world,V2 p,float ground) {
    if constexpr (requires{world.housing.floor(p,ground);}) return world.housing.floor(p,ground);
    return ground;
}

template<class W>
inline bool clearSight(const W& world,V3 from,V3 to) {
    V3 hit;
    if constexpr (requires{world.housing.trace(from,to,hit);})
        if (world.housing.trace(from,to,hit)) return false;
    if constexpr (requires{world.rockIndex.trace(world.props,from,to,hit);})
        if (world.rockIndex.trace(world.props,from,to,hit)) return false;
    if constexpr (requires{world.forest.index.trace(world.forest.standing,from,to,hit);})
        if (world.forest.index.trace(world.forest.standing,from,to,hit)) return false;
    return true;
}

// This temporary map keeps natural resources out from under rocks
// and flowers. Large solids also get an exact visibility check.
struct Cover {
    static constexpr int cols=128,rows=88;
    std::array<uint8_t,cols*rows> height{};
    template<class W>
    explicit Cover(const W& world) {
        if constexpr (requires{world.props.v;}) {
            std::array<float,cols*rows> base;
            base.fill(INFINITY);
            for (size_t i=0;i<world.props.v.size();i+=3) {
                const auto& v=world.props.v[i];
                if (v.x< -16.f||v.x>=16.f||v.z<0.f||v.z>=22.f) continue;
                int x=int(floorf(v.x*4))+64,z=int(v.z*4),k=x+z*cols;
                if (!std::isfinite(base[k]))
                    base[k]=world.ground((x-63.5f)*.25f,(z+.5f)*.25f);
                float rise=v.y-base[k];
                if (rise<.075f||rise>1.84f) continue;
                height[k]=std::max(height[k],uint8_t(rise*100.f));
            }
        }
    }
    bool clear(V2 p,bool tall) const {
        int x=int(p.x*4+64),z=int(p.y*4);
        for (int j=z-2;j<=z+2;++j) for (int i=x-2;i<=x+2;++i) {
            if (i<0||j<0||i>=cols||j>=rows) continue;
            int span=std::max(std::abs(x-i),std::abs(z-j));
            if (height[i+j*cols]>(tall?34:19)+span*26) return false;
        }
        return true;
    }
};

// Preserve the clearings and reject collisions along the full span of a
// fallen pole. A bent bough needs clear ground at both ends and the middle.
template<class W>
inline void populate(const W& w,std::vector<Resource>& nodes) {
    nodes.clear();
    RNG r{uint32_t(84163+311*w.scene)};
    auto growCluster=[&](Item item,int n,Item tool=Item::Count) {
        Resource node;
        node.seed=hash32(r.seed+uint32_t(nodes.size())*917u);
        node.tool=tool;
        uint64_t owner=specimenId(0x10000u+w.scene,uint32_t(nodes.size()));
        for (int slot=0;slot<n;slot++)
            node.objects.push_back(grow(item,specimenId(owner,slot),slot,tool==Item::Pick,nodes.empty()));
        return node;
    };
    const float start=w.path(14.f);
    auto verge=[&](V2 p,Item item,int count) {
        auto node=growCluster(item,count);
        node.p=up(p,w.ground(p.x,p.y));
        nodes.push_back(std::move(node));
    };
    verge(V2{std::max(start+.19f,w.path(11.92f)-.41f),11.92f},Item::Stick,4);
    verge(V2{w.path(12.33f)+.586f,12.33f},Item::Stone,3);
    verge(V2{w.path(12.59f)-.576f,12.59f},Item::Fibre,8);
    Cover cover(w);

    auto free=[&](V2 p,float margin) {
        if (p.y<.35f||p.y>21.48f||fabsf(p.x)>16.85f) return false;
        if (fabsf(p.x)<2.f+margin&&p.y>5.75f-margin&&p.y<11.f+margin) return false;
        if (fabsf(p.x+2.14f)<1.39f+margin&&fabsf(p.y-7.45f)<3.574f+margin) return false;
        if (simd_distance_squared(p,V2{start,14.f})<sq(1.f+margin)) return false;
        for (auto& t:w.trunks)
            if (simd_distance_squared(t.p,p)<sq(t.radius+margin+.087f)) return false;
        for (auto& other:nodes) {
            V2 d=p-other.p.xz;
            float width=other.radius();
            if (other.item()==Item::Log) {
                float half=.5f*other.objects[0]->length;
                d-=other.axis*std::clamp(simd_dot(d,other.axis),-half,half);
                width=.263f;
            }
            if (simd_length_squared(d)<sq(width+margin+.114f)) return false;
        }
        return true;
    };
    auto scatter=[&](Item item,Item tool,int round,int count) {
        auto node=growCluster(item,count,tool);
        const bool pole=item==Item::Log,large=pole||tool==Item::Pick;
        for (int attempt=0;attempt<580;++attempt) {
            float z=r.range(.95f,20.75f);
            float x=w.path(z)+r.range(-6.25f,6.25f);
            if (round<(item==Item::Fibre?3:1)&&attempt<52) {
                z=r.range(11.65f,18.45f);
                x=start+r.range(-4.1f,4.1f);
            } else if (item==Item::Stone&&round<5) {
                z=r.range(.6f,4.5f);
                x=r.range(-6.3f,6.3f);
            }
            if (attempt>64) {
                x=r.range(-14.55f,14.55f);
                z=r.range(1.33f,20.65f);
            }
            V2 p{x,z};
            if (large&&fabsf(x-w.path(z))<.76f) continue;
            if (z<4.5f&&fabsf(x-w.path(z))<1.48f) continue;
            if (!cover.clear(p,large||item==Item::Fibre)||!free(p,pole?.284f:.351f)) continue;
            float h=w.ground(x,z);
            if (h<(item==Item::Fibre?.26f:.112f)) continue;
            node.p=up(p,h);
            if (!clearSight(w,node.p+Y*1.55f,node.p+Y*node.aimHeight())) continue;
            if (pole) {
                float half=.5f*node.objects[0]->length;
                if (fabsf(x)<2.15f+half&&z>5.6f-half&&z<11.1f+half) continue;
                node.axis=radial(r.f()*tau).xz;
                bool supported=true;
                float ends[2]{};
                for (int j=-3;j<=3&&supported;j++) if (j) {
                    V2 site=p+node.axis*(half*j/3.f);
                    if (!free(site,.24f)||fabsf(site.x-w.path(site.y))<.447f) {supported=false;break;}
                    float y=w.ground(site.x,site.y);
                    if (y<.055f||fabsf(y-h)>.72f) {supported=false;break;}
                    if (std::abs(j)==3) ends[j>0]=y;
                }
                if (!supported||fabsf(h-.5f*(ends[0]+ends[1]))>.174f) continue;
            }
            nodes.push_back(std::move(node));
            return;
        }
    };
    // Neighbouring plants remain separate material specimens. Interleave
    // habitat placement so early species do not claim every open patch.
    for (int k=0;k<32;++k) {
        if (k<6) scatter(Item::Stone,Item::Pick,k,5+r.pick(3));
        if (k<22) scatter(Item::Fibre,Item::Count,k,8+r.pick(4));
        if (k<16) scatter(Item::Stick,Item::Count,k,2+r.pick(3));
        if (k<13) scatter(Item::Stone,Item::Count,k,2+r.pick(2));
        scatter(Item::Log,Item::Count,k,1);
    }
}
}
