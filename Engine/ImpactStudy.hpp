#pragma once
#include "FieldRun.hpp"

namespace sw {

// Reproducible camera positions only. Every swing, crack, release and
// landing goes through the same fixed-step player actions as a live run.
struct ImpactStudy {
    Eye player{};
    V3 site{},normal{},edgePoint{},foundation{};
    int swings=0,tree=-1;
    float clock=0;
    static bool has(const std::string& name){
        return name=="knap"||name=="scar"||name=="worn"||name=="fresh"||
               name=="ruin"||name=="pickwood"||name=="post"||name=="struck";
    }
    void start(World& w,const std::string& name){
        FieldRun f(w);
        f.firstTools();
        if(name=="ruin"||name=="post"){
            f.backpack();f.house();f.equip(Item::Axe);
            auto& p=w.housing.houses.front().plan;
            foundation=up(p.center,p.level);
            site=houseArt::post(p,0,0).atHeight(p.level+1.29f);
            f.require(f.aimPost(p.stock[1][0],site),"reach supporting post");
        }else if(name=="pickwood"){
            f.backpack();
            f.eye=w.camera(0);
            tree=f.faceTree();
            site=f.cutSite(w.forest.trees[tree]);
            f.equip(Item::Pick);
            f.require(f.aimBlow(tree,0),"pick edge meets wood");
        }else{
            if(w.scene!=0)throw std::runtime_error("The quarry camera is on the coast");
            f.equip(Item::Axe);f.eye=f.quarry();
            auto hit=f.forecast(f.eye);
            f.require(hit.surface==Impact::Rock,"quarry");
            site=hit.point;normal=hit.normal;edgePoint=hit.toolPoint;
            if(name=="worn"||name=="struck"){
                for(int i=0;i<4;i++)f.chop();
                f.wait(.74f);
            }
        }
        if(name=="fresh"||name=="worn"){
            // Turn towards open sky to inspect the exact retained flake.
            f.eye=w.camera(.33f);
            f.eye.yaw=-.64f;f.eye.pitch=.1f;
        }
        player=f.eye;w.actions.notice=0;w.actions.cues.clear();
    }
    Eye frame(World& w,const std::string& name,float t,float dt){
        bool house=name=="ruin"||name=="post";
        bool wood=name=="pickwood";
        bool blade=name=="worn"||name=="fresh";
        if(!blade&&name!="struck"&&!w.actions.swing&&clock>=.19f+swings*.67f){
            FieldRun route(w);
            bool swing=swings<(name=="knap"?4:1);
            if(house&&swings&&!w.housing.houses.empty()){
                auto& p=w.housing.houses.front().plan;
                swing=p.panels[0]!=HousePart::Empty&&route.aimPost(p.stock[1][0],site,swings);
                if(swing)player=route.eye;
            }
            if(wood&&swings&&swings<3){
                swing=route.aimBlow(tree,swings);
                if(swing)player=route.eye;
            }
            if(swing){
                w.actions.use(w,player);
                w.actions.releaseUse(w,player);
                swings++;
            }
        }
        w.step(player,dt);clock+=dt;
        if(blade){
            auto pose=strokePose(player,w.actions.edge,0,w.meadow.clock);
            V3 target=pose.frame.point(edgePoint)-pose.frame.x*.014f;
            V3 view=pose.frame.z*(simd_dot(pose.frame.z,player.p-target)>0?1.f:-1.f);
            Eye e{target+unit(view+pose.frame.x*(1.42f-.76f*t)+pose.frame.y*.23f)*.124f,0,0,34.f};
            e.lookAt(target);return e;
        }
        if(name=="scar"||name=="struck"){
            Eye e{site+unit(normal*.76f+player.right()*(.96f-t*.36f)+Y*.16f)*
                (name=="scar"?.223f:.133f),0,0,name=="scar"?40.f:32.f};
            e.lookAt(site);return e;
        }
        if(name=="post"){
            Eye e{site+V3{.41f,.12f,.442f},0,0,37.f};
            e.lookAt(site);return e;
        }
        if(house){
            V3 center=foundation+Y*blend(1.37f,.81f,smooth(.38f,1.25f,clock));
            Eye e{center+V3{-3.1f+1.2f*t,2.01f+.54f*t,4.62f},0,0,51.f};
            e.lookAt(center);return e;
        }
        if(wood&&clock>.87f){
            Eye e{site+radial(1.03f)*.735f+Y*.085f,0,0,42.f};
            e.lookAt(site);return e;
        }
        return player;
    }
};
}
