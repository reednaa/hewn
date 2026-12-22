#pragma once
#include "Walker.hpp"

namespace sw::trial {
// The route planner can see the location of natural clusters. Progress is
// limited to the same movement, contact, inventory and crafting APIs as play.
struct Expedition {
    World& w;
    Walker walker;
    Eye e;
    float metres=0;
    int frames=0;
    std::vector<int> visited;
    explicit Expedition(World& world):w(world),e(w.spawn){}
    template<class Draw>bool axe(Draw draw){
        auto& s=w.survival;
        auto& bag=s.inv;
        auto step=[&](V2 axes){
            auto old=e.p;
            walker.advance(w,e,axes,false,false,1.f/30);
            metres+=simd_distance(e.p.xz,old.xz);
            w.step(e,1./30.);
            draw(e,++frames);
        };
        for(Item kind:{Item::Stone,Item::Stick,Item::Fibre}){
            int needed=kind==Item::Stick?1:2;
            for(int tries=0;bag.count(kind)<needed;tries++){
                if(tries==5)return false;
                float best=45;
                int id=-1;
                for(int i=0;i<int(s.nodes.size());i++){
                    auto& n=s.nodes[i];
                    if(!s.active(i)||n.item()!=kind||validItem(n.tool)||std::find(visited.begin(),visited.end(),i)!=visited.end())continue;
                    float d=simd_distance(e.p,s.focus(i))+(n.count()<needed?3.f:0);
                    if(d<best){id=i;best=d;}
                }
                if(id<0)return false;
                visited.push_back(id);
                for(int j=0;j<570;++j){
                    auto target=s.focus(id);
                    Eye aim=e;aim.lookAt(target);
                    float diff=remainderf(aim.yaw-e.yaw,tau);
                    e.yaw+=std::clamp(diff,-.098f,.098f);
                    float range=simd_distance(e.p.xz,target.xz);
                    float pitch=range<3?aim.pitch:std::max(-.29f,aim.pitch);
                    e.pitch+=std::clamp(pitch-e.pitch,-.075f,.075f);
                    if(range<1.58f&&w.actions.resource(w,e)==id){
                        if(w.actions.interact(w,e))for(int k=0;k<9;k++)step({});
                        break;
                    }
                    step(V2{0,fabsf(diff)<.27f?1.f:0.f});
                    if(j>50&&simd_length_squared(walker.velocity)<.001f&&range>2)break;
                }
            }
        }
        for(auto item:{Item::Stone,Item::Cord,Item::Axe}){
            if(!w.actions.craft(w,item))return false;
            for(int i=0;i<16;i++)step({});
        }
        return bag.has(Item::Axe);
    }
};
}
