#pragma once
#include "Archive.hpp"
#include "Exhibit.hpp"

namespace sw {

// The Finder app can stage the same starting positions as the film on
// demand. Powered equipment is confined to a separate sandbox.
struct PlayMode {
    const char* title;
    const char* shot;
    const char* hint;
    bool poweredTrial=false;
};
inline constexpr PlayMode playModes[]={
    {"Survival",nullptr,"E to gather   /   I for inventory   /   H for field notes"},
    {"Fell a Pine","practice","Swing the axe and change your angle to reach the uncut wood."},
    {"Chip a Boulder","knap","Hold Control to crouch, then click to swing the axe."},
    {"Cut Wood with a Pick","pickwood","Click to strike the trunk with the pick."},
    {"Break a Shelter Post","ruin","Swing at the corner post and watch the frame."},
    {"Brush a Low Pine","bough","Walk under the bough to bend it. Click to shear leaves."},
    {"Cut Meadow Grass","grasscut","Hold Control to crouch. Click to cut, then walk through the clippings."},
    {"Mower Sandbox","mow","Click to power the rotor. Walk with W and set blade height with [ and ].",true}
};

inline Eye practiceStart(World& world,int mode){
    if(playModes[mode].poweredTrial){
        auto eye=world.grassCamera(0);
        world.meadow.mower.equipped=true;
        world.step(eye,1./60);
        return eye;
    }
    Exhibit route;
    std::string shot=playModes[mode].shot;
    auto eye=route.animate(world,shot,0,1.f/30);
    return ImpactStudy::has(shot)?route.impact.player:eye;
}

// Keep each landscape of each play mode in its own slot. Only inactive
// worlds keep an archive. A failed load leaves the current slot selected.
struct PlaySlots {
    struct Group {
        int lastScene=0;
        std::array<archive::Bytes,3> scenes;
    };
    std::array<Group,std::size(playModes)> groups;
    int mode=0;
    template<class Load>
    void select(int target,int scene,World& world,Eye eye,float time,Load load){
        if(target==mode&&scene==world.scene)return;
        auto& old=groups.at(mode);
        auto& next=groups.at(target).scenes.at(scene);
        const int from=world.scene;
        auto snapshot=archive::capture(world,eye,time);
        load(scene,next,scene==0&&next.empty()?target:0);
        old.lastScene=from;
        old.scenes[from]=std::move(snapshot);
        archive::Bytes{}.swap(next);
        mode=target;
    }
    std::string prefix()const{
        if(mode==0)return "survival";
        return std::string("practice-")+playModes[mode].shot;
    }
};
}
