#include "Archive.hpp"
#include "FieldRun.hpp"
#include <cassert>
#include <unordered_set>
using namespace sw;
static int64_t total(World& w){
    int64_t mg=0;
    for(auto& h:w.housing.houses)for(auto& s:h.plan.stock)mg+=stockMilligrams(s);
    mg+=stockMilligrams(w.housing.loose);
    for(auto& d:w.forest.wood)mg+=int64_t(d.grams)*1000;
    for(auto& d:w.forest.debris.chips)mg+=d.milligrams;
    for(auto& n:w.survival.nodes)mg+=stockMilligrams(n.objects);
    mg+=stockMilligrams(w.survival.inv.stock());
    if(auto load=w.survival.inv.hauled())mg+=load->milligrams();
    for(auto& rock:w.stoneDamage.rocks)mg-=rock.milligrams;
    return mg;
}
static void restore(World& w,Eye eye){
    auto bytes=archive::capture(w,eye,1.f);
    auto copy=std::make_unique<World>();
    copy->scene=w.scene;copy->style=w.style;copy->build();
    float clock=0;
    archive::resume(*copy,eye,clock,bytes);
    assert(clock==1.f&&total(*copy)==total(w));
    assert(bytes==archive::capture(*copy,eye,clock));
    assert(copy->housing.solids.v.size()==w.housing.solids.v.size());
    assert(std::memcmp(copy->housing.solids.v.data(),w.housing.solids.v.data(),
          w.housing.solids.v.size()*sizeof(Vertex))==0);
}

static void checkAssembly(const Housing& h){
    int first=0;
    std::unordered_set<uint64_t> ids;
    for(auto& m:h.members){
        assert(m.first==first&&m.end>first&&m.end%3==0);
        assert(h.memberAt(first)==&m&&h.memberAt(m.end-3)==&m);
        auto& group=h.houses[m.house].plan.stock[m.slot];
        auto item=std::find_if(group.begin(),group.end(),[&](auto& a){return a->id==m.id;});
        assert(item!=group.end()&&ids.insert(m.id).second);
        const auto& object=**item;
        if(object.item!=Item::Cord){
            assert(int(object.shape.v.size())==m.end-m.first);
            for(int i=m.first;i<m.end;i++){
                auto& v=object.shape.v[i-first];
                assert(simd_distance(m.pose.point(shaping::xyz(v)),shaping::xyz(h.solids.v[i]))<.00002f);
            }
        }
        first=m.end;
    }
    assert(first==int(h.solids.v.size())&&!h.memberAt(first)&&!h.memberAt(-1));
    for(auto& house:h.houses)for(auto& group:house.plan.stock)
        for(auto& a:group)assert(ids.erase(a->id));
    assert(ids.empty());
}

// A controlled contact for isolating a particular hinge, thread or stone
// inside the assembly. The destructive tests below use actual hand swings.
static WoodImpact contact(const Housing& h,ArtifactRef article,float energy){
    for(auto& m:h.members)if(m.id==article->id){
        for(int i=m.first;i<m.end;i+=3){
            auto v=h.solids.v.data()+i;
            V3 a=shaping::xyz(v[0]),b=shaping::xyz(v[1]),c=shaping::xyz(v[2]);
            if(simd_length_squared(cross(b-a,c-a))<1.e-15f)continue;
            V3 normal=unit(cross(b-a,c-a));
            WoodImpact hit;
            hit.surface=Impact::House;
            hit.face=i;hit.material=v->attrs&255;
            hit.normal=normal;hit.point=(a+b+c)/3.f;
            hit.motion=-normal*sqrtf(2.f*energy/.61f);
            hit.momentum=.61f*simd_length(hit.motion);
            hit.energy=energy;hit.contacts={hit.point};
            return hit;
        }
    }
    assert(false);return {};
}

static void repair(FieldRun& r){
    auto& w=r.w;
    auto& h=w.housing;
    auto& p=h.houses.front().plan;
    auto& inv=w.survival.inv;
    auto before=total(w);
    auto flax=p.stock[1][8];
    assert(flax->item==Item::Fibre);
    r.collect(Item::Fibre,1);
    auto replacement=inv.find(Item::Fibre);
    auto gate=p.stock[1][4];
    assert(h.impact(w,contact(h,flax,2.f)));
    assert(p.lost[1]&&h.loose.size()==1&&h.loose[0]==flax);
    assert(p.stock[1][4]==gate&&p.gate(0)&&p.roof);
    checkAssembly(h);
    restore(w,r.eye);
    assert(total(w)==before);
    r.eye=r.buildingView();
    h.toggle();
    h.update(w,r.eye,inv);
    assert(h.selected()==HousePart::Door&&h.valid&&!h.cladding());
    assert(h.place(w,r.eye,inv));
    assert(!p.lost[1]&&p.stock[1][8]==replacement&&p.stock[1][4]==gate);
    assert(!inv.find(replacement->id));
    checkAssembly(h);
    for(int i=0;i<50&&!h.loose.empty();i++)r.wait(.1f);
    assert(total(w)==before);
    bool recovered=false;
    for(auto& n:w.survival.nodes)for(auto& a:n.objects)recovered|=a==flax;
    assert(recovered);
}

static void hinge(FieldRun& r){
    auto& w=r.w;
    auto& h=w.housing;
    auto& p=h.houses[0].plan;
    int64_t before=total(w);
    auto bar=p.stock[1][4],hinge=p.stock[1][6];
    auto e=r.buildingView();
    assert(bar->item==Item::Stick&&hinge->item==Item::Cord);
    assert(h.toggleDoor(e)&&p.open[0]);
    checkAssembly(h);
    assert(h.impact(w,contact(h,hinge,5.f)));
    assert(!p.gate(0)&&!p.open[0]&&!h.doorNear(e)&&p.roof);
    assert(p.lost[1]&&p.baseCount(1)==3);
    assert(std::find(h.loose.begin(),h.loose.end(),hinge)!=h.loose.end());
    assert(std::any_of(w.forest.wood.begin(),w.forest.wood.end(),[&](const auto& b){return b.record==bar;}));
    assert(total(w)==before);
    checkAssembly(h);
    restore(w,r.eye);
    r.wait(.5f);
    assert(total(w)==before);
}

static void failure(int scene){
    auto ptr=std::make_unique<World>();
    World& w=*ptr;
    w.scene=scene;w.style=BedStyle::Joined;w.build();
    FieldRun r(w);
    r.firstTools();r.backpack();r.house();
    if(scene==0)r.cladding();
    auto& h=w.housing;
    auto& plan=h.houses[0].plan;
    checkAssembly(h);
    if(scene==2)repair(r);
    if(scene==1)hinge(r);
    r.equip(scene==1?Item::Pick:Item::Axe);
    int64_t original=total(w);
    auto post=plan.stock[1][0];
    auto roof=plan.stock[5][0];
    assert(!h.impact(w,contact(h,post,0.f)));
    assert(plan.stock[1][0]==post&&total(w)==original);
    V3 target=houseArt::post(plan,0,0).atHeight(plan.level+1.29f);
    int swings=0;
    while(plan.panels[0]!=HousePart::Empty&&swings<24){
        auto before=plan.stock[1][0];
        assert(r.aimPost(before,target,swings));
        auto hit=r.forecast(r.eye);
        assert(hit.surface==Impact::House&&h.memberAt(hit.face)->id==before->id);
        r.chop();
        assert(total(w)==original);
        ++swings;
    }
    assert(!plan.roof&&plan.stock[1].empty()&&plan.stock[5].empty());
    assert(!h.sheltered(plan.center)&&!h.doorNear(r.buildingView()));
    assert(!plan.stock[2].empty()&&!plan.stock[4].empty());
    assert(h.falling.active()>0&&w.forest.active>0);
    // A released rafter may already have shed a branch during the swing.
    // Require its original body and account for the whole source tree.
    bool found=false;
    int64_t roofMass=0;
    for(auto& b:w.forest.wood)if(b.shape.treeId==roof->shape.treeId){
        if(b.id==roof->id){
            assert(b.record==roof||(!b.record&&b.grams<roof->grams));
            found=true;
        }
        roofMass+=int64_t(b.grams)*1000;
    }
    for(auto& chip:w.forest.debris.chips)if(chip.origin==roof->shape.treeId)roofMass+=chip.milligrams;
    assert(found&&roofMass==roof->milligrams());
    int pieces=0,atoms=0;
    int64_t stem=0;
    for(auto& body:w.forest.wood)if(body.shape.treeId==post->shape.treeId){
        assert(treeparts::valid(body.shape));
        ++pieces;stem+=1000LL*body.grams;
    }
    for(auto& part:w.forest.debris.chips)if(part.origin==post->shape.treeId){
        stem+=part.milligrams;atoms+=int(part.atoms.size());
    }
    assert(stem==post->milligrams()&&pieces>=2&&atoms>0);
    checkAssembly(h);
    restore(w,r.eye);
    auto count=h.falling.active();
    r.wait(1.4f);
    assert(total(w)==original&&h.falling.active()<count);
    printf("  scene %d, %s, %d swings, %d timber sections, %d atoms, %lld mg accounted for\n",
           scene,itemName(w.actions.held),swings,pieces,atoms,static_cast<long long>(stem));
}
int main(){
    for(int scene=0;scene<3;scene++)failure(scene);
}
