#pragma once
#include "Practice.hpp"
#include <cstdlib>

namespace trial {
inline bool arm(const std::string& shot){return shot=="arm"||shot=="armhit";}
inline bool body(const std::string& shot){return shot=="body"||shot=="bodyhit";}
inline bool valley(const std::string& shot){return shot=="valley"||shot=="spin";}
inline bool staged(const std::string& shot){return arm(shot)||body(shot)||valley(shot);}

// Use the same starting state as the native generated survival world.
// Freeze only the seed. The water, walker and body keep stepping.
inline void landscape(sw::World& world,const std::string& shot){
    if(!valley(shot))return;
    const char* seed=std::getenv("HEWN_TRIAL_SEED");
    world.generate(seed?std::stoull(seed):560137);
}

template<class W>
sw::Eye begin(W& world,const std::string& shot,sw::Interface& ui){
    ui.survival=!arm(shot)&&!body(shot);
    if(ui.survival){
        auto eye=world.camera(0);
        if constexpr(requires{world.body;})
            if(valley(shot)||shot=="idle"||shot=="walk")world.body.start(eye,false);
        return eye;
    }
    std::string_view mode=body(shot)?"body":"arm";
    for(size_t i=1;i<std::size(sw::playModes);i++)
        if(mode==sw::playModes[i].shot)return sw::practiceStart(world,int(i));
    throw std::runtime_error("Practice mode unavailable");
}

// Exercise a live shot, the damaged section overlay and inspection poses.
template<class W>
void simulatePractice(W& world,sw::Eye eye,const std::string& shot,int frame){
    if(body(shot)){
        if constexpr(requires{world.body;}){
            if(shot=="bodyhit"&&frame==0){
                world.body.target=20;
                if(!world.actions.bow.incoming(world))throw std::runtime_error("Could not stage body trial");
            }
            if(frame==20)world.body.inside=true;
            if(frame==45)world.body.inspect=false;
            if(frame==75)world.body.inspect=true;
            if(frame==90)world.body.target=0;
        }
    }else{
        if(shot=="armhit"&&frame==0&&!world.actions.bow.incoming(world))
            throw std::runtime_error("Could not stage the forearm trial");
        if(frame==18)world.arm.inspecting=true;
        if(frame==75)world.arm.inspecting=false;
        if(frame>=0&&frame%22==0&&shot=="arm")
            world.arm.lane=(world.arm.lane+1)%sw::Forearm::laneCount;
    }
    world.step(eye,1./120.);
}
}
