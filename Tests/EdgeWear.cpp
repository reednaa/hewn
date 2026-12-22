#include "FieldRun.hpp"
#include "Archive.hpp"
#include <cassert>
#include <cstdio>
#include <set>

using namespace sw;

static bool identical(const Mesh& a,const Mesh& b){
    return a.v.size()==b.v.size()&&!memcmp(a.v.data(),b.v.data(),a.v.size()*sizeof(Vertex));
}
static int account(const World& w,uint64_t origin,const std::vector<int>& missing){
    std::set<int> ids;
    int mg=0;
    for(auto& chip:w.forest.debris.chips)if(chip.origin==origin){
        assert(chip.mineral&&chip.milligrams>0&&!chip.shape.v.empty());
        for(int id:chip.atoms)assert(ids.insert(id).second);
        mg+=chip.milligrams;
    }
    assert(std::equal(ids.begin(),ids.end(),missing.begin(),missing.end()));
    return mg;
}
static void damage(){
    auto storage=std::make_unique<World>();
    auto& w=*storage;
    w.style=BedStyle::Joined;
    w.build();
    FieldRun f(w);
    f.firstTools();f.equip(Item::Axe);
    f.eye=f.quarry();
    auto& inv=w.survival.inv;
    auto fresh=inv.find(Item::Axe);
    assert(fresh->edgeLoss()==0);
    auto& action=w.actions;
    auto first=f.forecast(f.eye);
    assert(first.valid()&&first.surface==Impact::Rock&&first.flake>=0);
    assert(simd_distance(first.point,first.toolPose.point(first.toolPoint))<1.e-5f);
    auto flakes=workshop::of(fresh->parts,Item::Stone);
    auto initial=flakes[first.flake];
    auto origEdge=action.edge;
    Eye away=f.eye;
    away.pitch=1.15f;
    assert(f.forecast(away).surface!=Impact::Rock);
    auto oldEye=f.eye;
    f.eye=away;
    f.chop();
    assert(inv.find(Item::Axe)==fresh&&w.stoneDamage.rocks.empty());
    f.eye=oldEye;
    f.chop();
    auto battered=inv.find(Item::Axe);
    auto knocked=workshop::of(battered->parts,Item::Stone);
    assert(battered!=fresh&&battered->id==fresh->id&&battered->edgeLoss()>0);
    assert(knocked[first.flake]->mineralState&&knocked[first.flake]->id==initial->id);
    for(int k=0;k<int(flakes.size());k++)if(k!=first.flake)assert(knocked[k]==flakes[k]);
    assert(identical(knocked[first.flake]->original(),initial->shape));
    assert(!identical(knocked[first.flake]->shape,initial->shape));
    assert(simd_distance(origEdge.grip,action.edge.grip)<1.e-6f);
    assert(simd_distance(origEdge.center,action.edge.center)<1.e-6f);
    assert(action.edge.cutting<1&&action.edge.flat>0);
    assert(w.stoneDamage.rocks.size()==1&&w.stoneDamage.rocks.front().milligrams>0);
    auto& r=w.stoneDamage.rocks.front();
    auto next=f.forecast(f.eye);
    assert(next.surface==Impact::Rock&&simd_distance(first.point,next.point)>.0001f);
    printf("Axe struck a natural boulder at %.2f J, releasing %lld mg of rock and %d mg of edge. Reach changed by %.2f mm.\n",
        first.energy,r.milligrams,battered->edgeLoss(),action.edge.recession*1000);
    for(int j=0;j<4;j++)f.chop();
    battered=inv.find(Item::Axe);
    auto chipped=workshop::of(battered->parts,Item::Stone);
    int loss=0;
    for(auto& c:chipped)if(c->mineralState){
        auto weight=account(w,c->id,c->mineralState->removed);
        assert(weight==c->edgeLoss());
        loss+=weight;
    }
    assert(loss>0&&loss+battered->milligrams()==fresh->milligrams());
    for(auto& rock:w.stoneDamage.rocks)
        assert(account(w,rock.source,rock.removed)==rock.milligrams);
    auto bytes=archive::capture(w,f.eye,.6f);
    auto freshWorld=std::make_unique<World>();
    freshWorld->style=w.style;
    freshWorld->build();
    Eye eye{};float t=0;
    archive::resume(*freshWorld,eye,t,bytes);
    assert(bytes==archive::capture(*freshWorld,eye,t));
    auto& loaded=*freshWorld;
    assert(identical(loaded.props,w.props));
    auto& bag=loaded.survival.inv;
    auto worn=bag.find(Item::Axe);
    assert(worn->milligrams()==battered->milligrams()&&identical(worn->shape,battered->shape));
    assert(loaded.actions.edge.cutting==action.edge.cutting);
    assert(loaded.actions.unlash(loaded,worn));
    for(auto& a:worn->parts)assert(bag.find(a->id)==a);
    assert(loaded.actions.craft(loaded,Item::Axe));
    auto rebound=bag.find(Item::Axe);
    assert(rebound->id==worn->id&&rebound->parts==worn->parts);
    assert(identical(rebound->shape,worn->shape)&&rebound->edgeLoss()==loss);
    printf("All tool and rock cell IDs and %d mg of detached flint accounted for after save, unlash and rebind.\n",loss);
}
static void pick(){
    auto storage=std::make_unique<World>();
    auto& w=*storage;
    w.style=BedStyle::Joined;w.build();
    FieldRun f(w);
    f.firstTools();f.backpack();
    auto& s=w.survival;
    int id=f.faceSource(Item::Stone,Item::Pick);
    auto forecast=f.forecast(f.eye);
    auto a=s.contact(id,forecast.face).object;
    assert(a&&forecast.surface==Impact::Source&&forecast.source==id);
    Eye close=f.eye;
    f.eye.p-=f.eye.forward()*1.56f;
    int count=s.nodes[id].count();
    f.chop();
    assert(s.nodes[id].count()==count&&!s.inv.find(a->id));
    f.eye=close;f.chop();
    assert(s.nodes[id].count()==count-1&&s.inv.find(a->id)==a);
    int tree=f.faceTree();
    f.equip(Item::Pick);
    assert(f.aimBlow(tree,0));
    auto h=f.forecast(f.eye);
    assert(h.tree==tree&&h.surface==Impact::Tree);
    f.chop();
    assert(w.forest.last.tree==tree&&w.forest.last.removed>0);
    assert(simd_distance(h.point,w.forest.last.p)<.0001f);
    printf("A pick missed from a distance, freed exactly the touched nodule up close, then cut %d cells from a standing pine.\n",w.forest.last.removed);
}
int main(){
    damage();
    pick();
}
