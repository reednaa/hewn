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
static void conserved(const Human& b){
    auto& f=b.fluid;
    int total=int(circulation().cells.size());
    assert(int(f.state.size())==total);
    assert(std::count(f.state.begin(),f.state.end(),Blood::Wet)==f.remaining);
    assert(std::count(f.state.begin(),f.state.end(),Blood::Trapped)==f.inside);
    std::vector<bool> seen(total);
    int carried=0;
    for(auto& channel:b.circuit.channels)for(auto id:channel.packets){
        assert(id<total&&!seen[id]&&f.state[id]==Blood::Wet);
        seen[id]=true;++carried;
    }
    assert(carried==f.remaining);
    int outside=int(f.drops.size());
    for(auto& spot:f.spots){assert(spot.units>0);outside+=spot.units;}
    assert(outside==f.outside()&&outside+f.inside+f.prior+f.remaining==total);
    assert(fabsf(b.blood-float(f.remaining)/total)<1.e-6f);
}
static void puncture(){
    // The renderer must remove the original surface at the channel.
    Mesh skin;
    V3 x=X*.07f,y=Y*.07f;
    skin.quad(-x-y,x-y,x+y,y-x,0xffddbb,Plaster);
    ContactIndex surface;
    surface.build(skin);
    V3 hit{};
    assert(surface.trace(skin,Z*.01f,-Z*.01f,hit));
    bloodArt::puncture(skin,0,{},Blood::Opening{Chest,{},Z,{},4,4});
    surface.build(skin);
    assert(!surface.trace(skin,Z*.01f,-Z*.01f,hit));
    assert(surface.trace(skin,x*.5f+Z*.01f,x*.5f-Z*.01f,hit));

    // Empty a small supply. Transit and resting drops cannot create
    // additional blood even when another pulse reaches the same wound.
    BloodGrid grid(.01f);
    for(int i=0;i<10;i++)grid.cells.push_back({-Z*(.01f*i),Chest,true});
    Blood flow;
    float reserve=1;
    flow.init(grid,reserve,0);
    flow.open(Chest,{},Z,1);
    flow.outDue=20;
    flow.advance(grid,.01f,1,1,0,Chest,{},reserve);
    assert(reserve==0&&flow.outside()==10&&flow.escaped()==0);
    flow.advance(grid,.01f,1,1,0,Chest,{},reserve);
    assert(flow.drops.size()==10&&flow.remaining==0);
}
static void frames(World& w,Eye e,int count){
    for(int i=0;i<count;i++)w.step(e,1./120.);
}
int main(){
    puncture();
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
    conserved(b);
    assert(b.fluid.remaining>1000&&b.fluid.holes.empty()&&b.physics.segments.empty());
    for(auto& cell:circulation().cells)assert(sections()[cell.part].at(cell.p)!=Air);
    auto healthy=b;
    auto reset=[&]{
        for(auto& s:bow.shafts)assert(inv.put(s.object));
        for(auto& arrow:bow.outside)assert(inv.put(arrow));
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
        assert(!b.fluid.holes.empty()&&b.fluid.outside()>0);
        assert(b.physics.segments.size()==Parts);
        conserved(b);
        for(int t=Brain;t<Tissues;t++)if(std::string_view(materials[t].name)==targets[i].label)
            assert(b.lost[targets[i].part][t]>0);
        for(auto [id,loss]:b.wounds)assert(loss>0&&loss<=1&&sections()[id>>24].at(Human::site(id))!=Air);
    }
    reset();
    auto& pump=b.circuit;
    auto& left=pump.channels[Circulation::Left];
    auto& aorta=pump.channels[Circulation::node(Chest,Circulation::Arterial)];
    auto& returning=pump.channels[Circulation::node(Chest,Circulation::Venous)];
    auto firstPacket=left.packets.front();
    for(int i=0;i<15;i++)b.advance(1.f/120,false);
    assert(std::find(aorta.packets.begin(),aorta.packets.end(),firstPacket)!=aorta.packets.end());
    assert(left.fill()<1&&aorta.pressure>aorta.rest);
    for(int i=0;i<1050;i++)b.advance(1.f/120,false);
    assert(pump.beats>10&&pump.returnFlow>2&&pump.output>2&&returning.displacement>0);
    assert(b.blood==1&&b.fluid.outside()==0);
    conserved(b);
    auto rest=pump.rate;
    b.effort=1;b.advance(1.f/120,false);assert(pump.rate>rest);
    b.lost[Chest][Heart]=100;
    for(int i=0;i<1200;i++)b.advance(1.f/120,false);
    assert(pump.rate==0&&pump.output<.01f&&aorta.pressure<.6f);
    conserved(b);
    hit("Forearm vein");
    assert(b.lost[LFore][Vein]>0);
    hit("Right thigh");
    assert(b.fluid.holes.size()==2&&b.fluid.inside==0);
    assert(simd_dot(b.fluid.holes[0].n,b.fluid.holes[1].n)<0);
    auto& struck=b.physics.segments[RThigh];
    assert(simd_length(struck.motion.omega)>.001f&&simd_length(struck.offset.origin)>.00001f);
    // Observe the same finite cells in transit, in runoff, in flight and at rest.
    bool local=false,film=false,detached=false;
    for(int i=0;i<160;i++){
        bow.step(w,1.f/120,e);
        for(auto& d:b.fluid.drops){
            assert(d.part==RThigh);
            local|=d.travel>0;
            film|=d.film;
            detached|=d.travel==0&&!d.film&&d.v.y<-.5f;
        }
    }
    assert(local&&film&&detached&&!b.fluid.spots.empty());
    assert(b.fluid.escaped()>0&&b.fluid.escaped()<=b.fluid.outside());
    int supplied=0,drained=0;
    for(size_t i=0;i<circulation().cells.size();i++)if(circulation().cells[i].part==RThigh){
        if(b.fluid.state[i]==Blood::Wet)++supplied;else ++drained;
    }
    assert(supplied>0&&drained>0&&drained<b.fluid.outside());
    auto& first=b.fluid.spots.front().p;
    assert(fabsf(first.y-w.ground(first.x,first.z))<.001f);
    conserved(b);
    hit("Left lung");
    assert(b.lungs()<.8f&&b.lost[Chest][RightLung]==0);
    for(int i=0;i<600;i++)b.advance(1.f/120,true);
    assert(b.breath<.8f&&b.draw()<.9f&&b.internal>0);
    assert(b.fluid.inside>0&&b.fluid.outside()>0);
    conserved(b);
    hit("Heart");assert(b.pump()<.3f&&b.draw()==0&&b.pace()==0);
    {
        // Restore in mid-fall, with the lodged arrow and leaking chest.
        assert(b.physics.falling);
        auto saved=archive::capture(w,e,1);
        auto copy=std::make_unique<World>();copy->build();
        Eye eye;float elapsed=0;
        archive::resume(*copy,eye,elapsed,saved);
        assert(copy->body.physics.falling&&archive::capture(*copy,eye,elapsed)==saved);
        for(int i=0;i<300;i++){
            bow.step(w,1.f/120,e);
            copy->actions.bow.step(*copy,1.f/120,eye);
            for(int part=0;part<Parts;part++){
                int parent=PlayerPhysics::parent[part];
                if(parent<0)continue;
                auto socket=PlayerPhysics::attachment(part);
                auto local=b.physics.segments[part].offset.point(socket);
                assert(simd_distance(b.pose[part].point(socket),b.pose[parent].point(local))<.025f);
                if(part==LCalf||part==RCalf)assert(simd_dot(b.pose[part].x,b.pose[parent].x)>.97f);
            }
        }
        assert(archive::capture(*copy,eye,4)==archive::capture(w,e,4));
        auto hip=b.pose[Hips].origin;
        float height=hip.y-w.ground(hip.x,hip.z);
        assert(height>.04f&&height<.35f);
        auto& shaft=bow.shafts.front();
        assert(shaft.impact==Impact::Person);
        assert(simd_distance(shaft.point,b.pose[shaft.part].point(shaft.anchor))<.00001f);
        conserved(b);
    }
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
    assert(b.fluid.holes.size()==1);
    b.inside=b.vascular=true;
    auto data=archive::capture(w,turn,2);
    auto other=std::make_unique<World>();other->build();
    Eye restored;float time=0;
    archive::resume(*other,restored,time,data);
    assert(archive::capture(*other,restored,time)==data);
    assert(other->body.inside&&other->body.vascular&&other->body.wounds==b.wounds&&other->body.pace()==b.pace());
    frames(*other,e,24);frames(w,e,24);
    assert(archive::capture(*other,e,3)==archive::capture(w,e,3));
    assert(a.interact(w,e)&&inv.find(arrow->id)==arrow&&bow.shafts.empty()&&b.leg(0)<.5f);
    for(int i=0;i<160;i++)bow.step(w,1.f/120,e);
    assert(!b.fluid.spots.empty());
    conserved(b);
    auto pooled=archive::capture(w,e,5);
    other=std::make_unique<World>();other->build();
    archive::resume(*other,restored,time,pooled);
    assert(archive::capture(*other,restored,time)==pooled);
    frames(*other,e,15);frames(w,e,15);
    assert(archive::capture(*other,e,6)==archive::capture(w,e,6));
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
    puts("  Impact physics, collapse, blood conservation, runoff, grip, gait, organs, recovery and replay passed.");
}
