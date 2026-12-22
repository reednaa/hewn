#include "Practice.hpp"
#include "Walker.hpp"
#include <cassert>
#include <cstdio>
#include <memory>
#include <set>

using namespace sw;

// Exercise the same switching and practice setup as the macOS menus.
// No display, external saves or prepared initial world are required.
int main(){
    PlaySlots slots;
    std::unique_ptr<World> w;
    Eye eye;
    float time=0;
    auto load=[&](int scene,const archive::Bytes& data,int start){
        auto next=std::make_unique<World>();
        next->scene=scene;
        assert(next->style==BedStyle::Voronoi);
        next->build();
        time=0;
        eye=start?practiceStart(*next,start):next->camera(0);
        if(!data.empty())archive::resume(*next,eye,time,data);
        w=std::move(next);
    };
    load(0,{},0);
    assert(w->survival.inv.grams()==0);
    auto move=[&](int mode,int scene){
        slots.select(mode,scene,*w,eye,time,load);
        assert(slots.mode==mode&&w->scene==scene);
    };
    auto select=[&](int mode){move(mode,slots.groups[mode].lastScene);};
    auto snapshot=[&]{return archive::capture(*w,eye,time);};
    // A survival scene, then an independent second landscape.
    FieldRun(*w).firstTools();
    auto cove=snapshot();
    move(0,1);
    time=13.25f;
    auto river=snapshot();
    std::set<std::string> names{slots.prefix()};
    std::array<archive::Bytes,std::size(playModes)> after;
    for(int mode=1;mode<int(std::size(playModes));++mode){
        select(mode);
        assert(names.insert(slots.prefix()).second);
        if(playModes[mode].human()){
            assert(w->body.active&&w->body.practice&&w->actions.held==Item::Bow);
            assert(w->actions.bow.incoming(*w));
            for(int i=0;i<30;i++)w->step(eye,1./120.);
            assert(!w->body.wounds.empty()&&w->body.lungs()<1);
            after[mode]=snapshot();
            continue;
        }
        if(playModes[mode].arm()){
            assert(w->arm.active&&w->actions.held==Item::Bow);
            assert(w->actions.bow.incoming(*w));
            for(int i=0;i<30;i++)w->step(eye,1./120.);
            assert(!w->arm.cuts.empty()&&w->arm.limit()<1);
            after[mode]=snapshot();
            continue;
        }
        if(playModes[mode].workshop()){
            auto& inv=w->survival.inv;
            assert(w->actions.held==Item::Count&&!inv.has(Item::Axe)&&!inv.has(Item::Cord));
            assert(inv.has(Item::Stick)&&inv.has(Item::Stone,2)&&inv.has(Item::Fibre,2));
            assert(slots.prefix()=="practice-workshop");
            after[mode]=snapshot();
            printf("  Inventory and Crafting, %zu gathered objects, no tools\n",inv.stock().size());
            continue;
        }
        if(playModes[mode].poweredTrial){
            assert(w->survival.inv.grams()==0&&w->meadow.mower.equipped);
            auto& m=w->meadow;
            auto all=m.total();
            assert(w->actions.use(*w,eye));
            Walker walk;
            for(int i=0;i<75;i++){
                walk.advance(*w,eye,{0,1},false,false,1.f/60);
                w->step(eye,1./60.);
            }
            assert(m.cuts>100&&m.total()==all&&m.conserved());
            assert(w->actions.use(*w,eye)&&!m.mower.powered);
            printf("  Mower sandbox, %d cuts.\n",m.cuts);
            after[mode]=snapshot();
            continue;
        }
        assert(w->actions.held==(mode==3?Item::Pick:Item::Axe));
        std::string_view shot=playModes[mode].shot;
        bool grass=shot=="grasscut";
        Walker walker;
        for(int i=0;i<60;i++){
            walker.advance(*w,eye,{},false,mode==2||grass,1.f/60);
            w->step(eye,1./60.);
        }
        FieldRun f(*w);
        f.eye=eye;
        if(grass||shot=="bough"){
            auto& m=w->meadow;
            auto before=w->forest.debris.chips.size();
            auto mass=m.total();
            int cuts=m.cuts;
            f.chop();
            if(grass){
                assert(m.cuts>cuts&&m.total()==mass&&m.conserved());
                printf("  Crouching stroke cut %d stems\n",m.cuts-cuts);
            }else{
                size_t leaves=0;
                auto& chips=w->forest.debris.chips;
                for(size_t j=before;j<chips.size();j++)leaves+=chips[j].foliage;
                assert(leaves>0);
                printf("  Raised stroke detached %zu leaves\n",leaves);
            }
            after[mode]=snapshot();
            continue;
        }
        auto hit=f.forecast(eye);
        assert(hit.valid());
        assert(hit.surface==(mode==2?Impact::Rock:mode==4?Impact::House:Impact::Tree));
        size_t before=w->forest.debris.chips.size();
        f.chop();
        assert(w->forest.debris.chips.size()>before);
        if(mode==2)assert(w->actions.edge.loss>0);
        after[mode]=snapshot();
        printf("  %s, %.3f J, %zu released fragments\n",playModes[mode].title,hit.energy,
               w->forest.debris.chips.size()-before);
    }
    select(0);
    assert(w->scene==1&&snapshot()==river);
    move(0,0);
    assert(snapshot()==cove);
    for(int mode=1;mode<int(std::size(playModes));++mode){
        select(mode);
        assert(snapshot()==after[mode]);
    }
    bool caught=false;
    try{
        slots.select(0,0,*w,eye,time,[](int,const auto&,int){throw std::runtime_error("Test failure");});
    }catch(const std::runtime_error&){caught=true;}
    assert(caught&&slots.mode==int(after.size())-1&&snapshot()==after.back());
    select(0);
    assert(snapshot()==cove);
    puts("  Survival and practice restored independently, including a failed switch.");
}
