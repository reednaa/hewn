#include "Practice.hpp"
#include "Walker.hpp"
#include <cassert>
#include <cstdio>

using namespace sw;
using namespace sw::anatomy;
static int choose(const char* label){
    for(int i=0;i<targetCount;i++)if(std::string_view(label)==targets[i].label)return i;
    assert(false);return -1;
}
static void frames(World& w,Eye e,int count){
    for(int i=0;i<count;i++)w.step(e,1./120.);
}
int main(){
    auto world=std::make_unique<World>();
    auto& w=*world;
    w.build();
    int mode=0;
    while(mode<int(std::size(playModes))&&!playModes[mode].human())mode++;
    assert(mode<int(std::size(playModes)));
    Eye e=practiceStart(w,mode);
    auto& a=w.actions;
    auto& b=w.body;
    auto& bow=a.bow;
    auto& inv=w.survival.inv;
    assert(b.practice&&b.inspect&&b.active&&!w.arm.active&&inv.count(Item::Arrow)==3);
    auto healthy=b;
    auto reset=[&]{
        for(auto& s:bow.shafts)assert(inv.put(s.object));
        bow=Archery{};b=healthy;
        assert(inv.count(Item::Arrow)==3);
    };
    auto shoot=[&](int target){
        b.target=target;assert(bow.incoming(w));
        for(int i=0;i<20;i++)bow.step(w,1.f/120,e);
        assert(!b.wounds.empty()&&b.blood<=1&&b.internal>=0&&b.internal+b.blood<=1.001f);
    };
    auto hit=[&](const char* label){reset();shoot(choose(label));};
    for(int i=0;i<targetCount;i++){
        reset();shoot(i);
        auto& t=targets[i];
        printf("  %-17s   %-13s   %.0f%% draw   %.0f%% pace\n",t.label,materials[b.lastTissue].name,b.draw()*100,b.pace()*100);
        auto& injury=b.lost[t.part];
        assert(injury[Skin]>0);
        for(int t=Brain;t<Tissues;t++)if(std::string_view(materials[t].name)==targets[i].label)
            assert(b.lost[targets[i].part][t]>0);
        for(auto [id,loss]:b.wounds)assert(loss>0&&loss<=1&&sections()[id>>24].at(Human::site(id))!=Air);
    }
    hit("Left lung");
    assert(b.lungs()<.8f&&b.lost[Chest][RightLung]==0);
    for(int i=0;i<600;i++)b.advance(1.f/120,true);
    assert(b.breath<.8f&&b.draw()<.9f&&b.internal>0);
    hit("Heart");assert(b.pump()<.3f&&b.draw()==0&&b.pace()==0);
    hit("Liver");assert(b.lost[Belly][Liver]>0&&b.leak(true)>b.leak(false));
    hit("Left kidney");assert(b.lost[Belly][LeftKidney]>0&&b.lost[Belly][RightKidney]==0);
    hit("Left eye");assert(b.sight(0)==0&&b.sight(1)==1&&b.grip(1)>.99f);
    shoot(choose("Right eye"));assert(b.vision()==0);
    hit("Right tendon");assert(b.grip(0)>.99f&&b.grip(1)==0&&!a.use(w,e));
    hit("Left upper arm");assert(b.grip(0)<.9f&&b.grip(1)>.99f);
    assert(a.use(w,e));frames(w,e,110);assert(bow.draw==b.draw());
    a.releaseUse(w,e);assert(bow.shafts.size()==2);
    hit("Spine");assert(b.pace()==0&&b.grip(1)>.99f);
    Walker immobile;
    Eye still=e;
    immobile.advance(w,still,{0,1},true,false,.1f);
    assert(simd_distance(still.p.xz,e.p.xz)==0);
    auto distance=[&]{
        Walker walker;Eye eye=e;
        for(int i=0;i<10;i++)walker.advance(w,eye,{0,1},false,false,1.f/60);
        return simd_distance(eye.p.xz,e.p.xz);
    };
    reset();auto stride=distance();assert(stride>0);
    hit("Left knee");
    assert(b.leg(0)<.5f&&b.leg(1)>.99f&&b.pace()<.75f);
    assert(distance()<.75f*stride);
    Walker limp;limp.jump(w);assert(!limp.airborne);
    auto& s=bow.shafts.front();
    assert(s.impact==Impact::Person&&s.part==LCalf);
    auto old=s.point;
    auto arrow=s.object;
    auto turn=e;turn.yaw+=1.1f;
    frames(w,turn,16);
    assert(simd_distance(old,s.point)>.04f&&simd_distance(s.point,b.pose[s.part].point(s.anchor))<.00001f);
    b.inside=true;
    auto data=archive::capture(w,turn,2);
    auto other=std::make_unique<World>();other->build();
    Eye restored;float time=0;
    archive::resume(*other,restored,time,data);
    assert(archive::capture(*other,restored,time)==data);
    assert(other->body.inside&&other->body.wounds==b.wounds&&other->body.pace()==b.pace());
    frames(*other,e,24);frames(w,e,24);
    assert(archive::capture(*other,e,3)==archive::capture(w,e,3));
    assert(a.interact(w,e)&&inv.find(arrow->id)==arrow&&bow.shafts.empty()&&b.leg(0)<.5f);
    reset();b.inspect=false;
    assert(a.use(w,e));frames(w,e,110);assert(bow.draw==1);
    a.releaseUse(w,e);frames(w,e,5);assert(b.wounds.empty());
    reset();
    auto through=[&](V3 point,float energy){
        return b.sweep(point-b.pose[Chest].z*.50f,point+b.pose[Chest].z*.5f,1,.002f,[&](float){return energy;});
    };
    auto chest=b.pose[Chest];
    auto miss=through(chest.point({.199f,-.122f,0}),20);
    assert(miss.initial==0&&b.wounds.empty());
    auto stop=through(chest.point({.083f,.030f,0}),8);
    assert(stop.part==Chest&&b.lost[Chest][RightLung]==0&&b.lost[Chest][Bone]>0);
    puts("  Bodies, grip, gait, organs, cover from ribs, recovery and archive replay passed.");
}
