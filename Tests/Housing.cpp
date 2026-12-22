#include "World.hpp"
#include "Windfall.hpp"
#include <cassert>
#include <cstdio>
#include <cstring>

using namespace sw;
using I=Item;
using P=HousePart;

// Start with no supplies. Camera cuts shorten the walks between objects,
// while harvesting, fitting, retrieval and disassembly use game operations.
struct Site: World {
    float tilt=0, bias=0;
    explicit Site(int index) {
        scene=index;
        style=BedStyle::Joined;
        build();
        if(forest.wood.empty()){populateWindfall(*this);forest.rebuild();}
        assert(!survival.inv.grams()&&!survival.inv.hauled()&&housing.houses.empty());
    }
    float ground(float x,float z)const{return World::ground(x,z)+x*tilt+bias;}
    Eye at(V2 p)const{return Eye{up(p,ground(p.x,p.y)+1.58f),0,-.36f};}
    Eye builder()const{return at({0,11.5f});}
    Eye facing(const HousePlan& plan,int side)const{
        Eye e=at(plan.world(0,3.11f,side));
        auto p=plan.world(0,HousePlan::radius,side);
        e.lookAt(up(p,plan.grade(p)+1.05f));
        return e;
    }
    void gather(I item,int count) {
        auto& s=survival;
        while(s.inv.count(item)<count){
            if(item==I::Cord){
                gather(I::Fibre,2);
                assert(s.inv.craft(I::Cord));
                continue;
            }
            int id=s.nearest(camera(0).p,item);
            assert(id>=0);
            Eye e=s.approach(*this,id);
            assert(s.target(e)==id&&s.harvest(id,e));
        }
    }
    void prepare(){
        gather(I::Stick,3);
        gather(I::Stone,5);
        gather(I::Fibre,12);
        assert(survival.inv.craft(I::Stone));
        gather(I::Cord,3);
        assert(survival.inv.craft(I::Axe)&&survival.inv.craft(I::Pack));
    }
    void supply(P part){
        for(auto req:houseCost(part))if(req.item==I::Cord)gather(req.item,req.count);
        for(auto req:houseCost(part))gather(req.item,req.count);
    }
    ArtifactRef branch(){
        for(int i=0;i<int(forest.wood.size());i++){
            const auto& d=forest.wood[i];
            if(d.shape.limbs.empty()||d.shape.limbs[0].role!=TreeRole::Branch)continue;
            auto id=d.id;
            const auto& l=d.shape.limbs[0];
            V3 grip=d.pose.point(blend(l.a,l.b,.32f));
            for(int k=0;k<18;k++){
                V2 q=grip.xz+radial(k*tau/18).xz*.96f;
                Eye e=at(q);
                e.lookAt(grip);
                if(forest.sight(e).body!=i||simd_distance(constrain(q,q),q)>.025f)continue;
                assert(forest.pick(i,survival.inv));
                auto a=survival.inv.find(id);
                assert(a&&Housing::fitsBrush(*a));
                return a;
            }
        }
        assert(false&&"No reachable bough");
        return {};
    }
    // Empty the bag between disassembly steps by setting the same objects
    // down as ground pickups, so a whole shelter never has to fit in a pack.
    void layDown(const Stock& stock) {
        int j=0;
        for(const auto& a:stock){
            V2 q{-.64f+.13f*(j++%10),14.f+.12f*float(survival.nodes.size()%13)};
            if(survival.inv.find(a->id)){
                assert(survival.discardId(up(q,ground(q.x,q.y)),a->id));
                assert(survival.nodes.back().objects.front()==a);
            }else{
                assert(std::count_if(forest.wood.begin(),forest.wood.end(),
                    [&](const auto& body){return body.record==a;})==1);
            }
        }
    }
};

static void blocked(Site& w,Eye e,bool remove=false) {
    auto& h=w.housing;
    auto& inv=w.survival.inv;
    auto before=inv;
    int r=h.revision;
    size_t size=h.solids.v.size(),count=h.houses.size();
    bool ok=remove?h.remove(w,e,inv):h.place(w,e,inv);
    assert(!ok&&!h.feedback.empty()&&before==inv);
    assert(r==h.revision&&size==h.solids.v.size()&&count==h.houses.size());
}

static void siting(Site& w) {
    auto& h=w.housing;
    auto& inv=w.survival.inv;
    auto e=w.builder();
    h.toggle();
    blocked(w,e);
    assert(h.selected()==P::Deck&&h.supplyNeeded().size()==2&&h.feedback.find("Need")!=std::string::npos);
    w.prepare();
    w.supply(P::Deck);
    w.bias=-5;
    blocked(w,e);
    w.bias=0; w.tilt=1.2f;
    blocked(w,e);
    w.tilt=0;
    blocked(w,w.at({17.9f,12.f}));
    w.trunks.push_back({{1.64f,8},.32f});
    blocked(w,e);
    h.cycle(); h.update(w,e,inv);
    assert(h.valid&&simd_distance(h.proposed().center,V2{0,8})>.5f);
    V2 found=h.proposed().center;
    e.pitch+=.025f;
    h.update(w,e,inv);
    assert(simd_distance_squared(found,h.proposed().center)<.00001f);
    w.trunks.pop_back();
    h.toggle();h.toggle();
    h.rotate();h.update(w,w.builder(),inv);
    assert(fabsf(h.proposed().angle-pi/12)<.0001f);
    h.toggle();
    assert(h.preview.v.empty()&&h.solids.v.empty());
}

// Reconstruct a rigidly placed article from the output triangles. Every
// colour, material, edge and distance back to the first vertex must agree.
static void rigid(const Mesh& output,size_t start,const Artifact& a){
    const auto& src=a.shape.v;
    assert(!src.empty()&&start+src.size()<=output.v.size());
    V3 root=shaping::xyz(src.front()),fitted=shaping::xyz(output.v[start]);
    for(size_t i=0;i<src.size();i++){
        size_t j=i-(i%3)+(i+1)%3;
        auto& v=output.v[start+i];
        assert(v.attrs==src[i].attrs&&v.albedo==src[i].albedo);
        V3 p=shaping::xyz(src[i]),q=shaping::xyz(v);
        assert(fabsf(simd_distance(p,root)-simd_distance(q,fitted))<.00004f);
        assert(fabsf(simd_distance(p,shaping::xyz(src[j]))-
                     simd_distance(q,shaping::xyz(output.v[start+j])))<.00004f);
    }
}
static void rigidDeck(Site& w) {
    auto& h=w.housing;
    auto& floor=h.houses.front().plan.stock[0];
    size_t start=0;
    for(auto kind:{I::Stone,I::Log})for(auto& a:floor)if(a->item==kind){
        rigid(h.solids,start,*a);
        start+=a->shape.v.size();
    }
    assert(start==h.solids.v.size());
}

static void assemble(Site& w){
    auto& h=w.housing;
    auto& inv=w.survival.inv;
    auto e=w.builder();
    h.toggle();
    int slot=0;
    for(P part:{P::Deck,P::Door,P::Window,P::Wall,P::Window,P::Roof}){
        h.update(w,e,inv);
        assert(h.selected()==part);
        w.supply(part);
        h.update(w,e,inv);
        assert(h.valid&&!h.preview.v.empty()&&h.supplyNeeded().empty());
        auto selected=h.proposed().stock[slot];
        for(const auto& a:selected)assert(inv.find(a->id)==a);
        auto before=stockMilligrams(inv.stock());
        assert(h.place(w,e,inv)&&h.houses.size()==1);
        assert(h.houses.front().plan.stock[slot]==selected);
        assert(before-stockMilligrams(inv.stock())==stockMilligrams(selected));
        for(const auto& a:selected)assert(!inv.find(a->id));
        if(!slot)rigidDeck(w);
        w.updateCover();
        ++slot;
    }
    const auto& p=h.houses.front().plan;
    assert(p.complete()&&!h.active&&h.preview.v.empty());
    assert(simd_distance_squared(p.center,V2{0,8})<.00001f&&p.panels[0]==P::Door);
    assert(fabsf(p.ground[0]-p.ground[2])>.05f);
    for(int i=0;i<4;i++)assert(fabsf(p.grade(p.post(i))-p.ground[i])<.001f);
    assert(h.fitsBasket(p.center,.38f)&&!h.fitsBasket(p.world(0,1),.38f));
    assert(h.occupied(p.center)&&h.floor(p.center,w.ground(0,8))==p.level);
}

static void walk(Site& w,int side=0){
    auto& h=w.housing;
    auto& p=h.houses.front().plan;
    Eye e=w.facing(p,side);
    V3 normal=up(p.front(side),0),q=h.gateTarget(0,side),hit;
    V2 outside=p.world(0,2.05f,side);
    assert(h.sheltered(p.center)&&h.doorNear(e));
    assert(h.trace(q+normal*.18f,q-normal*.18f,hit));
    assert(p.local(h.constrain(p.center,outside),side).y>.9f);
    auto original=p.stock[side+1];
    int revision=h.footprintRevision;
    assert(h.toggleDoor(e)&&!h.sheltered(p.center));
    assert(!h.trace(q+normal*.18f,q-normal*.18f,hit));
    V2 at=outside;
    for(int j=0;j<50;j++)at=h.constrain(at-p.front(side)*.041f,at);
    if(simd_distance(at,p.center)>.001f)fprintf(stderr,"scene %d side %d blocked at %.3f %.3f\n",w.scene,side,at.x,at.y);
    assert(simd_distance(at,p.center)<.001f&&h.occupied(at));
    Eye inSwing=w.at(p.world(0,.86f,side));
    inSwing.lookAt(up(p.world(0,HousePlan::radius,side),inSwing.p.y));
    assert(!h.toggleDoor(inSwing)&&p.open[side]);
    Eye inside=w.at(at);
    inside.lookAt(up(p.world(0,HousePlan::radius,side),inside.p.y));
    assert(h.toggleDoor(inside)&&h.sheltered(p.center));
    assert(p.stock[side+1]==original&&h.footprintRevision==revision);
    assert(h.trace(q+normal*.18f,q-normal*.18f,hit));
    assert(!h.trace(q,q,hit));
}

static void refit(Site& w) {
    auto& h=w.housing;
    Inventory& inv=w.survival.inv;
    auto e=w.builder();
    auto& p=h.houses.front().plan;
    auto previous=p.stock[2];
    h.toggle();
    h.rotate();h.update(w,e,inv);
    assert(h.selected()==P::Window&&h.selectedSide()==1);
    for(int k=0;k<3;k++)h.cycle();
    h.update(w,e,inv);
    assert(h.selected()==P::Door&&h.selectedSide()==1);
    w.gather(I::Cord,1);w.gather(I::Stick,1);
    assert(h.place(w,e,inv)&&p.panels[1]==P::Door);
    for(auto& a:previous)if(a->item==I::Log)
        assert(std::find(p.stock[2].begin(),p.stock[2].end(),a)!=p.stock[2].end());
    walk(w,1);
    h.toggle();h.rotate();h.update(w,e,inv);h.cycle();
    assert(h.place(w,e,inv)&&p.panels[1]==P::Window);
}

static int canopy(const Housing& h){
    int count=0;
    for(int x=-10;x<=10;x++)for(int z=-10;z<=10;z++)
        count+=std::isfinite(h.cover({x*.11f,8+z*.11f}));
    return count;
}

static void infill(Site& w) {
    auto& h=w.housing;
    auto& p=h.houses.front().plan;
    auto& inv=w.survival.inv;
    auto e=w.builder();
    int bare=canopy(h);
    for(int slot=1;slot<=5;slot++){
        int count=Housing::maxCourses(p.partAt(slot));
        for(int k=0;k<count;k++){
            w.gather(I::Cord,1);
            auto cord=inv.find(I::Cord);
            auto left=w.branch(),right=w.branch();
            if(slot==1){
                h.toggle();h.update(w,e,inv);
                assert(h.cladding()&&h.place(w,e,inv));
                h.toggle();
            }else assert(h.clad(w,e,inv,slot));
            const auto& stock=p.stock[slot];
            assert(stock[stock.size()-3]==left&&stock[stock.size()-2]==right&&stock.back()==cord);
            assert(Housing::courses(p,slot)==k+1);
        }
        assert(!h.clad(w,e,inv,slot));
    }
    int covered=canopy(h);
    assert(covered>bare&&covered>310);
    printf("  scene %d, %zu triangles, cover %.1f -> %.1f percent\n",
           w.scene,h.solids.v.size()/3,bare*100.f/441,covered*100.f/441);
    walk(w);
    V3 hit;
    for(int side:{1,3}){
        int clear=0;
        for(int j=-4;j<=4;j++)for(int k=0;k<8;k++){
            V2 q=p.world(j*.088f,1.186f,side);
            V3 at=up(q,p.grade(q)+1.18f+k*.085f),d=up(p.front(side),.0f)*.964f;
            clear+=!h.trace(at-d,at+d,hit);
        }
        assert(clear>0);
    }
}

static void persistence(Site& w) {
    auto& h=w.housing;
    auto saved=h.plans();
    auto data=h.solids.v;
    assert(h.restore(w,saved));
    assert(h.solids.v.size()==data.size()&&
        std::memcmp(h.solids.v.data(),data.data(),data.size()*sizeof(Vertex))==0);
    auto malformed=saved;
    malformed.front().stock[5].pop_back();
    assert(!h.restore(w,malformed));
    malformed=saved;
    malformed.front().stock[2][0]=malformed.front().stock[1][0];
    assert(!h.restore(w,malformed));
    malformed=saved;
    malformed.front().open[1]=true;
    assert(!h.restore(w,malformed));
    assert(!h.restore(w,{saved[0],saved[0]}));
    assert(h.sheltered({0,8})&&h.houses.front().plan.stock==saved[0].stock);
}

static void reclaim(Site& w) {
    auto& h=w.housing;
    auto& inv=w.survival.inv;
    auto& p=h.houses.front().plan;
    auto center=p.center;
    auto roof=w.at(center);
    roof.lookAt(roof.p+Y);
    auto harvest=[&](int slot){
        Eye e=slot==0?w.builder():slot==5?roof:w.facing(p,slot-1);
        const auto& group=p.stock[slot];
        Stock returned(p.courses(slot)?group.end()-3:group.begin(),group.end());
        assert(h.remove(w,e,inv));
        w.layDown(returned);
    };
    h.toggle();
    for(int slot=1;slot<=5;slot++)while(p.courses(slot))harvest(slot);
    harvest(2);
    blocked(w,w.facing(p,0),true);
    harvest(5);
    for(int slot:{1,3,4})harvest(slot);
    blocked(w,w.at(center),true);
    harvest(0);
    assert(h.houses.empty()&&h.solids.v.empty()&&!h.occupied(center));
    h.toggle();
}

static void multiple(Site& w) {
    auto& h=w.housing;
    auto& inv=w.survival.inv;
    auto e=w.builder();
    w.supply(P::Deck);
    h.toggle();
    assert(h.place(w,e,inv));
    w.supply(P::Deck);
    bool fit=false;
    Eye other{};
    for(int z=2;z<=18&&!fit;z++)for(int x=-14;x<=14&&!fit;x++){
        other=w.at({float(x),float(z)+3.5f});
        h.update(w,other,inv);
        fit=h.selected()==P::Deck&&h.valid;
    }
    assert(fit&&h.place(w,other,inv)&&h.houses.size()==2);
    auto plans=h.plans();
    assert(!plans[0].footprint().overlaps(plans[1].footprint()));
    assert(h.restore(w,plans));
    h.toggle();
    assert(h.remove(w,e,inv)&&h.houses.size()==1);
    assert(h.occupied(plans[1].center)&&!h.occupied(plans[0].center));
    assert(h.remove(w,other,inv)&&h.houses.empty());
}

// Use two intentionally staged poles. Neither hand-carry capacity nor
// removal of unrelated debris can stand in for the actual material.
static void staging(Site& w) {
    auto& h=w.housing;
    auto& inv=w.survival.inv;
    Eye e=w.builder();
    Stock staged;
    auto lift=[&](){
        w.gather(I::Log,1);
        ArtifactRef object=inv.find(I::Log);
        if(!inv.hauled()){
            ArtifactRef next;
            assert(inv.takeId(object->id,next)&&inv.haul(next));
        }
        assert(inv.hauled()==object);
        return object;
    };
    for(float s:{-1.f,1.f}){
        auto object=lift();
        Hauling carry;
        carry.follow(w,w.at({3.18f*s-.39f,8.75f+.5f*object->length}));
        assert(carry.release(w)&&!inv.hauled());
        assert(w.forest.wood.back().record==object);
        staged.push_back(object);
    }
    auto bodies=w.forest.wood.size();
    h.toggle();
    blocked(w,e);
    assert(w.forest.wood.size()==bodies);
    w.gather(I::Stone,4);
    h.update(w,e,inv);
    assert(h.valid&&h.cost.find("2 staged")!=std::string::npos);
    assert(h.place(w,e,inv)&&w.forest.wood.size()+2==bodies);
    auto stock=h.houses.front().plan.stock[0];
    assert(stock[0]==staged[0]&&stock[1]==staged[1]);
    rigidDeck(w);
    // Occupy the haul slot and part of the bare-hand allowance. At least
    // one returned pole must land as a resting body alongside the site.
    auto carried=lift();
    w.gather(I::Log,2);
    assert(h.remove(w,e,inv)&&h.houses.empty()&&inv.hauled()==carried);
    assert(w.forest.wood.size()+2>bodies);
    int pieces=0;
    for(auto& a:stock){
        int seen=inv.find(a->id)==a;
        for(const auto& body:w.forest.wood)if(body.record==a){
            assert(body.grams==a->grams&&body.id==a->id&&body.resting);
            assert(fabsf(body.clearance(w,body.pose))<.001f);
            ++seen;
        }
        assert(seen==1);
        ++pieces;
    }
    assert(pieces==6);
}

int main(){
    for(int scene=0;scene<3;scene++){
        Site w(scene);
        siting(w);
        auto before=std::count_if(w.bed.cells.begin(),w.bed.cells.end(),[](auto& c){return c.fixed;});
        assemble(w);
        walk(w);
        refit(w);
        infill(w);
        persistence(w);
        reclaim(w);
        auto after=std::count_if(w.bed.cells.begin(),w.bed.cells.end(),[](auto& c){return c.fixed;});
        assert(before==after);
    }
    Site more(0);
    more.prepare();
    multiple(more);
    Site stagingSite(0);
    staging(stagingSite);
}
