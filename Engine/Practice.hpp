#pragma once
#include "Archive.hpp"
#include "Exhibit.hpp"
#include <string_view>

namespace sw {

// The Finder app can stage the same starting positions as the film on
// demand. Powered equipment is confined to a separate sandbox.
struct PlayMode {
    const char* title;
    const char* shot;
    const char* hint;
    bool poweredTrial=false;
    bool workshop()const{return shot&&std::string_view(shot)=="workshop";}
    bool human()const{return shot&&std::string_view(shot)=="body";}
    bool arm()const{return shot&&std::string_view(shot)=="arm";}
};
inline constexpr PlayMode playModes[]={
    {"Survival",nullptr,"E to gather   /   I for inventory   /   H for field notes"},
    {"Fell a Pine","practice","Swing the axe and change your angle to reach the uncut wood."},
    {"Chip a Boulder","knap","Hold Control to crouch, then click to swing the axe."},
    {"Cut Wood with a Pick","pickwood","Click to strike the trunk with the pick."},
    {"Break a Shelter Post","ruin","Swing at the corner post and watch the frame."},
    {"Brush a Low Pine","bough","Walk under the bough to bend it. Click to shear leaves."},
    {"Cut Meadow Grass","grasscut","Hold Control to crouch. Click to cut, then walk through the clippings."},
    {"Mower Sandbox","mow","Click to power the rotor. Walk with W and set blade height with J and K.",true},
    {"Inventory and Crafting","workshop","Drag stone onto stone. Twist fibres, then drop wood onto the head."},
    {"The Draw Hand","arm","J / K   Shot height     R   Incoming arrow     Hold click   Test draw"},
    {"The Living Body","body","J / K   Aim     R   Incoming arrow     M   Anatomy     Q   Change view"}
};

inline Eye practiceStart(World& world,int mode){
    if(playModes[mode].arm()||playModes[mode].human()){
        FieldRun field(world);
        field.firstTools();
        field.equip(Item::Bow);
        auto eye=world.camera(0);
        eye.p.y=world.floor(eye.p.xz)+1.58f;
        if(playModes[mode].human()){
            eye.pitch=0;
            world.body.start(eye,true);
        }else{
            world.arm.active=true;
            world.arm.view=eye;
            world.arm.pose=Forearm::position(eye,{},0);
        }
        world.actions.notice=0;
        world.step(eye,0);
        return eye;
    }
    if(playModes[mode].workshop()){
        // Gather from the actual cove with the usual reach, aim and capacity checks.
        FieldRun field(world);
        field.start();
        auto eye=world.camera(0);
        world.step(eye,0);
        return eye;
    }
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
        std::array<archive::Bytes,4> scenes;
    };
    std::array<Group,std::size(playModes)> groups;
    int mode=0;
    template<class Load>
    void select(int target,int scene,World& world,Eye eye,float time,Load load){
        const int from=world.terrain?3:world.scene;
        if(target==mode&&scene==from)return;
        auto& old=groups.at(mode);
        auto& next=groups.at(target).scenes.at(scene);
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
