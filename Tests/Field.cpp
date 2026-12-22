#include "FieldRun.hpp"
#include <cassert>
#include <cstdio>
#include <unordered_set>
using namespace sw;

static void bowAndArrow(World& w,FieldRun& route){
    auto& a=w.actions;
    auto& inv=w.survival.inv;
    auto original=inv.find(Item::Bow);
    assert(original&&original->parts.size()==4);
    assert(a.unlash(w,original)&&!inv.find(original->id));
    for(auto& part:original->parts)assert(inv.find(part->id)==part);
    route.craft(Item::Bow);
    auto bow=inv.find(Item::Bow);
    assert(bow&&bow->parts==original->parts&&bow->grams==original->grams);
    auto shaft=inv.find(Item::Arrow);
    assert(shaft&&shaft->grams>0&&!shaft->parts.empty());
    route.equip(Item::Bow);
    Eye e=route.buildingView();
    e.pitch=-.972f;
    route.eye=e;
    assert(a.use(w,e));
    route.wait(.86f);
    assert(a.bow.draw==1.f&&inv.has(Item::Arrow,3));
    a.release();
    assert(!a.bow.drawing&&inv.count(Item::Arrow)==3);
    assert(a.use(w,e));
    route.wait(.34f);
    a.releaseUse(w,e);
    assert(a.bow.shots==1&&inv.count(Item::Arrow)==2);
    route.wait(.46f);
    assert(a.bow.shafts.size()==1);
    auto hit=a.bow.shafts.front();
    assert(hit.impact==Impact::Soil&&hit.object==shaft&&!inv.find(shaft->id));
    assert(fabsf(hit.point.y-w.ground(hit.point.x,hit.point.z))<.012f);
    e.lookAt(hit.point);
    assert(a.embedded(w,e)==0);
    assert(a.interact(w,e)&&inv.count(Item::Arrow)==3);
    assert(a.bow.shafts.empty()&&inv.find(shaft->id)==shaft);
}
static void harvestTree(World& w,FieldRun& route){
    auto& f=w.forest;
    route.eye=w.camera(0);
    const int id=route.faceTree();
    auto& tree=f.trees[id];
    const auto original=tree.shape.treeId;
    const auto count=w.survival.nodes.size();
    const auto total=treeparts::milligrams(tree.shape);
    // A transverse stroke can leave part of a leaf attached. Its uid
    // is shared by those portions. Its individual sites must be disjoint.
    std::unordered_set<uint64_t> tissue;
    auto key=[](uint32_t uid,int atom){return (uint64_t(uid)<<32)|uint32_t(atom);};
    for(auto& l:tree.shape.limbs)if(l.role==TreeRole::Foliage)
        for(int j=0;j<botany::LeafShear::end(l);j++)tissue.insert(key(l.uid,j));
    std::vector<uint32_t> ids;
    for(auto& l:tree.shape.limbs)ids.push_back(l.uid);
    auto mass=w.survival.inv.grams();
    auto start=f.wood.size();
    auto estimate=route.forecast(route.eye);
    assert(estimate.valid()&&estimate.tree==id);
    route.chop();
    assert(tree.cut.changed&&tree.cut.removed>0&&!tree.falling());
    assert(simd_distance(f.last.p,estimate.point)<1.e-5f);
    assert(!f.debris.chips.empty()&&f.debris.active());
    route.weaken(id);
    assert(tree.falling());
    route.settle(id);
    assert(f.wood.size()>start&&tree.cut.felled);
    auto& crown=f.wood[start];
    assert(crown.resting&&crown.shape.treeId==original);
    int64_t timber=0;
    std::unordered_set<uint32_t> found;
    auto standing=[&](const TreeLimb& l){
        found.insert(l.uid);
        if(l.role==TreeRole::Foliage)for(int j=0;j<botany::LeafShear::end(l);j++)
            assert(tissue.erase(key(l.uid,j))==1);
    };
    for(const auto& l:tree.shape.limbs)standing(l);
    for(const auto& body:f.wood)if(body.shape.treeId==original){
        timber+=treeparts::milligrams(body.shape);
        assert(treeparts::valid(body.shape));
        for(const auto& l:body.shape.limbs)standing(l);
    }
    assert(w.survival.nodes.size()==count&&w.survival.inv.grams()==mass);
    int chips=0,removed=0;
    for(const auto& chip:f.debris.chips)if(chip.origin==original){
        chips+=chip.milligrams;
        if(chip.foliage){
            found.insert(chip.uid);
            for(int atom:chip.atoms)assert(tissue.erase(key(chip.uid,atom))==1);
        }
        else removed+=int(chip.atoms.size());
    }
    for(auto id:ids)assert(found.contains(id));
    assert(removed==tree.cut.removed+f.landing.stoneAtoms&&removed>0);
    assert(tissue.empty());
    assert(total==treeparts::milligrams(tree.shape)+timber+chips);
    assert(w.bed.conserved({}));
    printf("  %d wood atoms released in %zu fragments, %.3f kg accounted for\n",
           removed,f.debris.chips.size(),total*1.e-6);
}
int main(){
    using enum Item;
    for(int scene=0;scene<3;scene++){
        World w;
        w.scene=scene;
        w.style=BedStyle::Joined;
        w.build();
        auto& a=w.actions;
        auto& inv=w.survival.inv;
        assert(w.housing.houses.empty()&&inv.grams()==0);
        assert(a.held==Item::Count&&!a.equip(w,Bow)&&!a.equip(w,Axe));
        assert(!w.tool.equipped&&!w.meadow.mower.equipped);
        FieldRun route{w};
        route.firstTools();
        bowAndArrow(w,route);
        route.backpack();route.stone();
        assert(inv.has(Pack)&&inv.has(Pick)&&inv.has(Spade));
        route.house();
        route.cladding();
        auto& h=w.housing;
        auto& plan=h.houses.front().plan;
        for(int slot=1;slot<=5;slot++)assert(plan.courses(slot)==h.maxCourses(plan.partAt(slot)));
        auto e=route.buildingView();
        assert(!h.active&&h.doorNear(e)&&h.sheltered(plan.center));

        // Undo one lashing from the gate and rebind its two particular
        // branches through the ordinary build controls.
        auto frame=plan.stock[1];
        e.lookAt(h.gateTarget());
        assert(a.buildMode(w)&&a.build(w,e,true));
        assert(plan.courses(1)==0&&frame.size()==plan.stock[1].size()+3);
        for(int k=1;k<=3;k++){
            const auto& part=frame[frame.size()-k];
            assert(inv.find(part->id)==part&&inv.prefer(part->id));
        }
        assert(a.build(w,e,false)&&frame==plan.stock[1]);
        assert(h.active&&a.buildMode(w)&&!h.active);

        route.collect(Stick,4);
        route.collect(Fibre,12);
        route.craft(Cord,2);
        route.equip(Bow);
        auto shoot=[&](V3 target,float seconds=.82f){
            float draw=saturate(ceilf(seconds*60.f)*1.37f/60.f);
            auto arrow=inv.find(Arrow);
            auto profile=workshop::profile(inv.find(Bow)->parts);
            // Splitting the shaft and point changes both mass and drag.
            // Aim at the fitted rail using the same flight step as Archery.
            float speed=profile.speed(*arrow,draw);
            float drag=std::clamp(.0038f*sq(arrow->diameter/.020f)*110.f/arrow->grams,.0006f,.026f);
            float distance=simd_distance(e.p.xz,target.xz);
            e.lookAt(target);
            for(int trial=0;trial<4;trial++){
                V2 dir={cosf(e.pitch),sinf(e.pitch)},p=dir*.64f,v=dir*speed;
                for(int i=0;i<120&&p.x<distance;i++){
                    v.y-=9.81f/120;
                    v*=1-drag*simd_length(v)/120;
                    p+=v*std::min(1.f/120,(distance-p.x)/v.x);
                }
                e.pitch+=atan2f(target.y-e.p.y-p.y,distance);
            }
            e.yaw-=(profile.drift+std::clamp(arrow->curve*.23f,-.012f,.012f))/cosf(e.pitch);
            route.eye=e;
            assert(a.use(w,e));route.wait(seconds);a.releaseUse(w,e);route.wait(.6f);
            assert(a.bow.shafts.size()==1);
            auto& lodged=a.bow.shafts.front();
            assert(lodged.object==arrow&&lodged.impact==Impact::House&&!inv.find(arrow->id));
            return lodged;
        };
        // The light gate rails can be knocked out of their lashings
        // at full draw. Use less force to leave a rail to catch the point.
        auto gate=shoot(h.gateTarget(),.215f);
        assert(plan.local(gate.point.xz).y>.8f);
        e.lookAt(gate.point);
        assert(a.interact(w,e)&&inv.find(gate.object->id)==gate.object);
        assert(!plan.open[0]&&a.interact(w,e)&&plan.open[0]);
        V3 hit;
        assert(!h.trace(e.p,gate.point-Z*.33f,hit));
        // Centre the shot on the upper rear rail. Its own curve and the
        // two post seats determine the target, including on uneven ground.
        auto& rail=houseArt::piece(plan.stock[3],Log,3);
        auto seat=[&](int k){
            auto upright=houseArt::post(plan,2,k);
            float x=(k?1.f:-1.f)*houseArt::postOffset;
            float y=houseArt::site(plan,x,HousePlan::radius,2,1.445f).y;
            return upright.atHeight(y)-Z*(.75f*upright.radius()+.315f*rail.diameter);
        };
        auto beam=houseArt::spanPose(rail,seat(0),seat(1),-Z+Y*.18f);
        auto rear=shoot(beam.at(0));
        assert(plan.local(rear.point.xz,2).y>.43f);
        V2 at=e.p.xz;
        for(int j=0;j<70;j++)at=w.constrain(at-V2{0,.05f},at);
        assert(simd_distance(at,plan.center)<.002f);
        Eye inside{up(at,w.floor(at)+1.58f)};
        inside.lookAt(rear.point);
        // Find the exposed shaft through the actual boughs. Move only to
        // reachable points inside the frame and keep the normal reach test.
        for(int step=0;step<16&&a.embedded(w,inside)<0;step++){
            V2 next=w.constrain(at+radial(step*sw::pi/8).xz*.42f,at);
            inside.p=up(next,w.floor(next)+(step%2?1.13f:1.58f));
            inside.lookAt(rear.point-unit(rear.velocity)*(.47f*rear.object->length));
        }
        assert(a.interact(w,inside)&&inv.find(rear.object->id)==rear.object);
        assert(inv.count(Arrow)==3&&a.bow.shafts.empty());

        // Weave inside the doorway, put the recovered arrow away and take
        // it back. A loaded basket cannot be dismantled.
        route.equip(Count);
        V2 step=plan.world(0,1.47f);
        Eye entry{up(step,w.floor(step)+1.58f),0,-.65f};
        auto& store=w.storage;
        // A torn gate panel can leave loose fibre directly in the
        // centre. Aim beside it while staying inside the same room.
        for(float yaw:{0.f,-.25f,.25f}){
            entry.yaw=yaw;
            entry.pitch=yaw==0?-.65f:-.45f;
            if(store.create(w,entry,inv))break;
        }
        assert(store.baskets.size()==1);
        const auto ribs=store.baskets.front().frame;
        assert(plan.contains(store.baskets.front().p.xz));
        entry.lookAt(store.focus(0));
        assert(store.target(w,entry)==0&&inv.prefer(rear.object->id));
        assert(store.move(0,inv,Arrow,1)&&store.baskets.front().find(Arrow)==rear.object);
        assert(!store.dismantle(w,entry,inv)&&!inv.find(rear.object->id));
        assert(store.move(0,inv,Arrow,-1)&&inv.find(rear.object->id)==rear.object);
        assert(store.dismantle(w,entry,inv)&&store.baskets.empty());
        for(const auto& piece:ribs)assert(inv.find(piece->id)==piece);
        assert(a.interact(w,e)&&!plan.open[0]);
        // An arrow can pull flax out of the panel even if it catches
        // in the rail. Closing a damaged gate cannot repair that gap.
        if(plan.lost[1]){
            assert(!(plan.lost[1]&~(7u<<8))&&!h.sheltered(plan.center));
            route.collect(Fibre,std::popcount(plan.lost[1]));
            e.lookAt(h.gateTarget());
            assert(a.buildMode(w)&&a.build(w,e,false)&&!plan.lost[1]);
        }
        assert(h.sheltered(plan.center));
        printf("Scene %d   %d gathering stops, %.2f kg carried, 3 shots, laced shelter, gate and basket\n",
               scene,route.visits,inv.grams()*.001f);
        route.eye=w.camera(.08f);
        harvestTree(w,route);
    }
}
