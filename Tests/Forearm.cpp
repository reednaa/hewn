#include "Practice.hpp"
#include <cassert>
#include <cstdio>

using namespace sw;

static void ticks(World& w,Eye eye,int n){
    for(int i=0;i<n;i++)w.step(eye,1./120.);
}

// Use the world's normal contact index with a single backing plate and
// record the residual velocity without fracturing the test fixture.
struct PlateWorld : World {
    float received=0;
    void arrowImpact(Shaft& s,V3,V3){received=simd_length(s.velocity);}
    void plate(float x){
        props.v.clear();
        auto center=arm.pose.origin+X*x;
        props.box(center,X*.001f,Y*.2f,Z*.2f,0x888888,Stone);
        rockIndex.build(props);
        received=0;
    }
};
static void backingPlate(PlateWorld& w){
    auto& bow=w.actions.bow;
    auto shoot=[&](float z,float plate){
        w.arm=Forearm{};
        w.arm.active=true;
        w.arm.pose.origin=V3{0,12,10};
        w.plate(plate);
        Shaft s{w.arm.pose.point(V3{-.12f,0,z}),X*28};
        s.object=w.survival.inv.find(Item::Arrow);
        bow.trace(w,s,s.point+X*.24f,w.arm.pose);
        return s.impact;
    };
    assert(shoot(.009f,-.08f)==Impact::Rock&&w.arm.cuts.empty());
    assert(shoot(.009f,.08f)==Impact::Arm&&w.received==0);
    assert(w.arm.lost[Forearm::Radius]>0&&w.arm.lost[Forearm::Ulna]==0);
    assert(shoot(-.048f,.08f)==Impact::Rock&&w.received>0&&w.received<28);
    assert(shoot(.07f,.08f)==Impact::Rock&&w.arm.cuts.empty());
}
int main(){
    auto world=std::make_unique<PlateWorld>();
    auto& w=*world;
    w.build();
    int mode=0;
    while(mode<int(std::size(playModes))&&!playModes[mode].arm())++mode;
    assert(mode<int(std::size(playModes)));
    Eye e=practiceStart(w,mode);
    auto& bow=w.actions.bow;
    auto& inv=w.survival.inv;
    assert(inv.count(Item::Arrow)==3);
    auto intact=w.arm;
    assert(w.actions.use(w,e));
    ticks(w,e,100);
    assert(bow.draw==1);
    w.actions.releaseUse(w,e);
    assert(w.arm.cuts.empty()&&bow.shafts.size()==1);
    float speed=simd_length(bow.shafts[0].velocity);
    assert(speed>0);
    auto reset=[&](){
        for(auto& s:bow.shafts)assert(inv.put(s.object));
        bow=Archery{};
        w.arm=intact;
        assert(inv.count(Item::Arrow)==3);
    };
    for(int i=0;i<Forearm::laneCount;i++){
        reset();
        w.arm.lane=i;
        auto expected=inv.find(Item::Arrow);
        assert(bow.incoming(w));
        ticks(w,e,15);
        auto& s=bow.shafts.front();
        assert(expected==s.object&&!inv.find(expected->id));
        auto& a=w.arm;
        printf("  %s   %zu sites   %.1f%% draw   %.4f loss/s\n",a.lanes[i].title,a.cuts.size(),a.limit()*100,a.leak());
        assert(a.blood<1&&a.blood>0);
        assert(!a.fluid.holes.empty()&&a.fluid.outside()>0);
        assert(a.fluid.outside()+a.fluid.remaining==int(Forearm::grid().cells.size()));
        if(i==0)assert(a.limit()==1&&s.impact==Impact::Flight);
        if(i==1){
            assert(a.limit()>0&&a.limit()<1&&a.lost[Forearm::Flexor]>0);
            assert(w.actions.use(w,e));
            ticks(w,e,110);
            assert(bow.draw==a.limit());
            w.actions.releaseUse(w,e);
            assert(bow.shafts.size()==2&&simd_length(bow.shafts.back().velocity)<speed);
        }
        if(i==2||i==5){
            assert(a.limit()==0&&!w.actions.use(w,e));
            w.actions.releaseUse(w,e);
            assert(inv.count(Item::Arrow)==2);
        }
        if(i==3){
            assert(a.lost[Forearm::Vessel]>0&&a.limit()>.9f);
            float before=a.limit();
            for(int j=0;j<1200;j++)a.advance(1.f/120);
            assert(a.limit()<before-.1f);
        }
        if(i==4){
            assert(s.impact==Impact::Arm&&a.lost[Forearm::Radius]>0);
            auto original=s.point;
            Eye turn=e;turn.yaw+=1;
            bow.bed=-1;
            a.inspecting=true;
            ticks(w,turn,12);
            assert(s.impact==Impact::Arm&&simd_distance(s.point,original)>.1f);
            assert(a.turn>0&&a.turn<1&&!bow.incoming(w));
            assert(simd_distance(s.point,a.pose.point(s.anchor))<1.e-5f);
            auto save=archive::capture(w,turn,1);
            auto other=std::make_unique<World>();other->build();
            Eye restored;float time=0;
            archive::resume(*other,restored,time,save);
            assert(archive::capture(*other,restored,time)==save);
            assert(other->actions.bow.shafts.front().object->id==expected->id);
            assert(other->arm.limit()==a.limit()&&other->arm.cuts==a.cuts);
            ticks(w,e,40);ticks(*other,e,40);
            assert(a.turn==1&&other->arm.turn==1);
            assert(other->arm.blood==a.blood&&other->arm.limit()==a.limit());
            assert(archive::capture(*other,e,2)==archive::capture(w,e,2));
            assert(w.actions.interact(w,e)&&inv.find(expected->id)==expected);
            assert(!bow.recover(0,inv)&&a.limit()<1);
        }
    }
    reset();
    backingPlate(w);
    puts("  Cover, penetration, grip, blood, moving attachments and archive replay passed.");
}
