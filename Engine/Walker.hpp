#pragma once
#include "World.hpp"
namespace sw {

// Movement is subdivided to keep the player footprint from tunnelling
// through a post, door or basket. Vertical camera damping is independent.
struct Walker {
    float stride=0,stepDistance=0,crouch=0,height=0,speed=0,brushDistance=0;
    bool airborne=false,rightFoot=false,swimming=false;
    V2 velocity{};
    void jump(const World& w){
        if(swimming||airborne||w.tool.busy()||w.meadow.mower.equipped||w.survival.inv.hauled())return;
        float support=w.body.active?std::min(w.body.leg(0),w.body.leg(1)):1.f;
        if(support<.3f)return;
        airborne=true;speed=3.05f*support;
    }
    void advance(World& w,Eye& e,V2 axes,bool sprint,bool duck,float dt){
        float q=simd_length_squared(axes);
        if(q>1)axes=simd_normalize(axes);
        float pace=w.meadow.mower.equipped?1.31f:duck?1.25f:sprint?4.35f:2.46f;
        if(w.actions.bow.drawing||w.housing.active)pace*=.62f;
        if(auto timber=w.survival.inv.hauled()){
            const float load=timber->grams*.001f;
            pace=std::min(pace,2.16f/(1.f+.032f*load));
        }
        if(w.body.active){
            if(sprint&&w.body.pace()<.72f)pace=std::min(pace,2.46f);
            pace*=w.body.pace();
        }
        if(w.tool.busy())pace=0;
        float depth=w.terrain?std::max(0.f,w.water.height(e.p.xz)-w.floor(e.p.xz)):0;
        swimming=depth>(swimming?1.04f:1.19f);
        if(swimming){height=std::max(0.f,depth-1.06f);speed=0;airborne=false;duck=false;}
        float wet=smooth(.04f,1.12f,depth);
        pace*=1-.54f*wet;
        V2 v=e.right().xz*axes.x+cross(Y,e.right()).xz*axes.y;
        V2 drift=wet>0?w.water.current(e.p.xz)*wet:V2{};
        V2 start=e.p.xz;
        float previous=w.floor(e.p.xz),oldHeight=height-crouch;
        auto step=[&](float impact){
            V2 ahead=grassUnit(velocity,cross(Y,e.right()).xz);
            V2 side=V2{-ahead.y,ahead.x};
            V2 foot=e.p.xz+side*(rightFoot?.101f:-.101f);
            float pace=simd_length(velocity);
            w.stepOnSoil(foot,ahead,pace,impact);
            w.meadow.stepOnGrass(w,foot,ahead,pace,impact);
            w.brushFoot(up(foot,w.floor(foot)+.053f),ahead,pace,impact);
            rightFoot=!rightFoot;
        };
        int n=std::max(1,int(ceilf(dt*120.f)));
        float tick=dt/n;
        for(int j=0;j<n;j++){
            velocity=blend(velocity,v*pace+drift,1.f-expf(-tick*(q>.01f?19.f:29.f)));
            if(simd_length_squared(velocity)<.0001f)velocity={0,0};
            V2 p=e.p.xz;
            if(!w.tool.busy()&&simd_length_squared(velocity)>.00001f){
                V2 next=w.constrain(p+velocity*tick,p,height);
                if(simd_distance_squared(next,p)<.0000001f){
                    next=w.constrain(p+V2{velocity.x*tick,0},p,height);
                    next=w.constrain(next+V2{0,velocity.y*tick},next,height);
                }
                e.p.xz=next;
            }
            float ground=w.floor(e.p.xz),delta=ground-previous;
            previous=ground;
            if(swimming){
                height=std::max(0.f,w.water.height(e.p.xz)-ground-1.06f);
            }else if(airborne||delta<-.22f){
                airborne=true;
                speed-=9.81f*tick;
                height+=speed*tick-delta;
                if(height<=0){
                    step(std::max(0.f,-speed));
                    height=speed=0;
                    airborne=false;
                    w.actions.sound(Cue::Footstep);
                }
            }else{
                float distance=simd_distance(p,e.p.xz);
                stride=fmodf(stride+distance*4.12f,tau);
                stepDistance+=distance;
                brushDistance+=distance;
                if(stepDistance>.765f){
                    stepDistance-=.765f;
                    step(0);
                    w.actions.sound(Cue::Footstep);
                }else if(brushDistance>=.044f){
                    // Only the moving leg brushes the tops between
                    // footfalls. Pressure at the sole is handled above.
                    brushDistance-=.044f;
                    float t=stepDistance/.765f;
                    V2 ahead=grassUnit(velocity,cross(Y,e.right()).xz);
                    V2 side=V2{-ahead.y,ahead.x};
                    V2 ankle=e.p.xz+side*(rightFoot?.101f:-.101f)-ahead*(.265f*(1-t));
                    float lift=.024f+.34f*t*(1-t);
                    w.meadow.stepOnGrass(w,ankle,ahead,simd_length(velocity),0,lift);
                    w.brushFoot(up(ankle,w.floor(ankle)+.053f+lift),ahead,simd_length(velocity),0);
                }
            }
        }
        crouch=blend(crouch,duck?.45f:0.f,1.f-expf(-dt*14.f));
        if(dt>0){
            V3 motion=up(e.p.xz-start,height-crouch-oldHeight)/dt;
            w.partLeaves(up(e.p.xz,previous+height),1.5f-crouch,motion);
        }
        float amplitude=airborne?0:.018f*saturate(simd_length(velocity)*.61f);
        if(w.body.active){
            w.body.stride=stride;
            w.body.effort=saturate(simd_length(velocity)/4.35f);
            w.body.moving=airborne?0:saturate(w.body.effort*2);
            w.body.crouch=crouch;
        }
        float target=(w.terrain?previous:std::max(previous,-.8f))+1.58f-crouch+height+amplitude*sinf(stride);
        e.p.y=blend(e.p.y,target,1.f-expf(-dt*(airborne?41.f:21.f)));
    }
};
}
