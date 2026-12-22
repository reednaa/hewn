#include "World.hpp"
#include <cassert>
#include <climits>
#include <cstdio>

using namespace sw;
using I=Item;

static int mass(const World& w) {
    const auto& s=w.survival;
    int total=s.inv.grams();
    if (auto a=s.inv.hauled()) total+=a->grams;
    for (const auto& node:s.nodes) total+=stockGrams(node.objects);
    for (const auto& b:w.storage.baskets) total+=b.grams()+stockGrams(b.frame);
    for (const auto& h:w.housing.houses) for (const auto& stock:h.plan.stock) total+=stockGrams(stock);
    return total;
}

static Eye here(const World& w,V2 target) {
    V2 p=target+V2{0,1.47f};
    return Eye{up(p,w.floor(p)+1.58f),0,-.65f};
}

static void gather(World& w,Item item,int count) {
    auto& s=w.survival;
    while (!s.inv.has(item,count)) {
        int id=s.nearest(w.camera(0).p,item);
        assert(s.active(id)&&s.harvest(id,s.approach(w,id)));
    }
}
static void materials(World& w,int n=1) {
    gather(w,I::Stick,4*n);
    gather(w,I::Fibre,12*n);
    for (int i=0;i<2*n;i++) assert(w.survival.inv.craft(I::Cord));
}

// Fire at an actual rib. A ray through a gap in the weave may miss.
static void compareRestore(const World& w) {
    const auto& original=w.storage;
    Storage copy;
    assert(copy.restore(w,original.baskets));
    auto& v=original.mesh.v;
    assert(!v.empty()&&v.size()==copy.mesh.v.size()&&v.size()%3==0);
    size_t widest=0;
    float area=0;
    for (size_t i=0;i<v.size();i++) {
        const auto& a=copy.mesh.v[i];
        const auto& b=v[i];
        assert(a.albedo==b.albedo&&a.attrs==b.attrs&&a.normal==b.normal);
        assert(simd_distance(shaping::xyz(a),shaping::xyz(b))<.00001f);
        if (i%3) continue;
        V3 p=shaping::xyz(b);
        float size=simd_length(cross(shaping::xyz(v[i+1])-p,shaping::xyz(v[i+2])-p));
        if (size>area) {area=size;widest=i;}
    }
    V3 p=shaping::xyz(v[widest]),q=shaping::xyz(v[widest+1]),r=shaping::xyz(v[widest+2]);
    V3 center=(p+q+r)/3.f,n=unit(cross(q-p,r-p))*.02f,x,y;
    assert(area>0&&original.trace(center+n,center-n,x)&&copy.trace(center+n,center-n,y));
    assert(simd_distance(x,y)<1.e-5f&&!copy.trace(center,center,x));
    assert(sweepContact(w,center+n,center-n,y)==Impact::Basket);
}

static void progression(World& w) {
    auto& storage=w.storage;
    auto& s=w.survival;
    auto& inv=s.inv;
    auto site=here(w,V2{0,8});
    int total=mass(w);
    assert(!inv.grams()&&storage.baskets.empty());
    assert(!storage.create(w,site,inv)&&!storage.feedback.empty());
    assert(storage.baskets.empty()&&!storage.revision);
    for (int id:{0,1,2}) assert(s.harvest(id,s.approach(w,id)));
    materials(w);
    Inventory before=inv;
    Stock expected;
    assert(before.extract(Storage::cost(),expected));
    assert(storage.create(w,site,inv)&&mass(w)==total);
    int id=storage.target(w,site);
    assert(id==0&&storage.valid(id)&&storage.nearest(site.p)==id);
    assert(storage.target(storage.approach(w,id))==id);
    auto& b=storage.baskets[id];
    assert(b.empty()&&b.frame==expected&&inv==before);
    assert(fabsf(b.p.y-w.floor(b.p.xz))<.001f);
    int revision=storage.revision;
    size_t frameVertices=storage.mesh.v.size();
    storage.update(w);
    assert(storage.revision==revision);
    Eye far=site;
    far.p.z+=5.f;
    assert(storage.target(far)==-1&&!storage.dismantle(w,far,inv));
    Eye away=site;
    away.yaw+=pi;
    assert(storage.target(away)==-1);
    auto stop=storage.constrain(b.p.xz,site.p.xz);
    assert(simd_distance(stop,b.p.xz)>b.radius);
    compareRestore(w);

    Stock stones=inv.of(I::Stone);
    assert(inv.prefer(stones[2]->id));
    assert(storage.transferLimit(id,inv,I::Stone,true)==3);
    assert(storage.move(id,inv,I::Stone,2));
    assert(b.contents==Stock({stones[2],stones[0]}));
    assert(storage.mesh.v.size()==frameVertices+stones[2]->shape.v.size()+stones[0]->shape.v.size());
    assert(!storage.dismantle(w,site,inv)&&mass(w)==total);
    assert(!storage.prefer(id,stones[1]->id)&&storage.prefer(id,stones[0]->id));
    assert(b.find(I::Stone)==stones[0]);
    compareRestore(w);
    assert(storage.move(id,inv,I::Stone,-1)&&inv.find(stones[0]->id)==stones[0]);
    assert(b.find(I::Stone)==stones[2]&&storage.move(id,inv,I::Stone,-1));
    assert(storage.mesh.v.size()==frameVertices&&b.empty());
    assert(storage.dismantle(w,site,inv)&&mass(w)==total);
    for (auto& a:expected) assert(inv.find(a->id)==a);
    for (auto& a:stones) assert(inv.find(a->id)==a);
    assert(storage.mesh.v.empty()&&storage.baskets.empty()&&storage.target(site)<0);
}

static void transfers(World& w) {
    auto& storage=w.storage;
    auto& s=w.survival;
    auto& inv=s.inv;
    auto eye=here(w,V2{0,8});
    int total=mass(w);
    assert(storage.create(w,eye,inv));
    auto& b=storage.baskets[0];
    auto failed=[&](int id,Item key,int n,uint64_t chosen=0) {
        auto before=inv;
        auto cargo=b.contents;
        int rev=storage.revision;
        assert(!storage.move(id,inv,key,n,chosen));
        assert(inv==before&&b.contents==cargo&&storage.revision==rev&&!storage.feedback.empty());
        assert(mass(w)==total);
    };
    failed(-1,I::Log,1);
    failed(1,I::Log,1);
    failed(0,I::Count,1);
    failed(0,I::Log,INT_MIN);
    failed(0,I::Log,INT_MAX);
    failed(0,I::Log,0);
    failed(0,I::Log,-1);
    gather(w,I::Log,1);
    failed(0,I::Log,1);
    assert(storage.transferLimit(0,inv,I::Log,true)==0);
    auto pole=inv.find(I::Log);
    assert(s.discardId(up(V2{0,10},w.ground(0,10)),pole->id));
    s.update(w);
    gather(w,I::Stick,2);
    gather(w,I::Fibre,4);
    assert(inv.craft(I::Cord)&&inv.craft(I::Cord));
    assert(inv.craft(I::Stone)&&inv.craft(I::Pick));

    // Fill the basket only with real chert collected in this landscape.
    // Stones near the limit differ in weight, so test the exact next one.
    int deposits=0;
    for (;;) {
        int limit=storage.transferLimit(0,inv,I::Stone,true);
        if (limit>0) {
            assert(storage.move(0,inv,I::Stone,limit)&&mass(w)==total);
            deposits+=limit;
        }
        if (inv.has(I::Stone)) break;
        int id=s.nearest(eye.p,I::Stone,I::Pick);
        assert(s.active(id));
        if(validItem(s.nodes[id].tool))assert(!s.harvest(id,s.approach(w,id),I::Pick));
        // Isolate transfer capacity from the impact simulation tested in Field.
        s.nodes[id].tool=I::Count;
        assert(s.harvest(id,s.approach(w,id)));
    }
    assert(b.count(I::Stone)==deposits&&b.grams()<=Storage::capacity);
    assert(inv.find(I::Stone)->grams>Storage::capacity-b.grams());
    failed(0,I::Stone,1);
    failed(0,I::Stone,1,inv.find(I::Stone)->id);
    int canTake=storage.transferLimit(0,inv,I::Stone,false);
    assert(canTake<b.count(I::Stone));
    failed(0,I::Stone,-canTake-1);
    compareRestore(w);
    auto original=storage.baskets;
    Storage copy;
    assert(copy.restore(w,original));
    auto invalid=[&](auto change) {
        auto bad=original;
        change(bad);
        int rev=copy.revision;
        assert(!copy.restore(w,bad)&&copy.revision==rev);
        assert(copy.baskets[0].contents==b.contents&&copy.baskets[0].frame==b.frame);
    };
    invalid([](auto& bad){bad[0].frame.pop_back();});
    invalid([](auto& bad){bad[0].contents[0]=bad[0].contents[1];});
    invalid([](auto& bad){bad[0].contents[0]=bad[0].frame[0];});
    invalid([](auto& bad){bad[0].contents[0].reset();});
    invalid([](auto& bad){bad.push_back(bad[0]);});
    invalid([](auto& bad){bad[0].p.x=NAN;});
    invalid([&](auto& bad){bad[0].contents=Stock{pole};});
    std::printf("  scene %d, %d individual cherts weighing %d g, next %d g refused\n",
                w.scene,deposits,b.grams(),inv.find(I::Stone)->grams);
}

static void multiple(World& w) {
    auto& storage=w.storage;
    auto& inv=w.survival.inv;
    int total=mass(w);
    auto left=here(w,V2{-.64f,8}),right=here(w,V2{.71f,8});
    materials(w,2);
    gather(w,I::Stone,3);
    auto before=inv;
    assert(storage.create(w,left,inv));
    auto after=inv;
    assert(!storage.create(w,left,inv)&&inv==after);
    assert(storage.create(w,right,inv));
    assert(storage.target(w,left)==0&&storage.target(w,right)==1);
    assert(storage.move(1,inv,I::Stone,2)&&storage.move(0,inv,I::Stone,1));
    compareRestore(w);
    assert(storage.move(0,inv,I::Stone,-1));
    compareRestore(w);
    assert(storage.dismantle(w,left,inv));
    assert(!storage.valid(1)&&storage.target(w,right)==0&&storage.baskets[0].count(I::Stone)==2);
    assert(!storage.dismantle(w,right,inv));
    assert(storage.move(0,inv,I::Stone,-2)&&storage.dismantle(w,right,inv));
    assert(mass(w)==total&&storage.mesh.v.empty());
    for (auto& a:before.stock()) assert(inv.find(a->id)==a);
}

static void groundAndFloor(World& w) {
    auto& storage=w.storage;
    auto& inv=w.survival.inv;
    int total=mass(w);
    gather(w,I::Fibre,10);
    assert(inv.craft(I::Cord)&&inv.craft(I::Cord)&&inv.craft(I::Pack));
    materials(w);
    gather(w,I::Stone,5);
    gather(w,I::Log,2);
    auto& housing=w.housing;
    Eye builder{{0,w.ground(0,11.5f)+1.58f,11.5f},0,-.36f};
    housing.toggle();
    assert(housing.place(w,builder,inv));
    auto plan=housing.houses[0].plan;
    auto edge=here(w,plan.center+V2{HousePlan::radius-.02f,0});
    auto before=inv;
    assert(!storage.create(w,edge,inv)&&inv==before);
    auto center=here(w,plan.center);
    assert(storage.create(w,center,inv));
    auto& b=storage.baskets[0];
    assert(fabsf(b.p.y-w.floor(b.p.xz))<.001f&&storage.target(w,center)==0);
    V2 q=plan.world(-.78f,0);
    assert(w.survival.discard(up(q,w.ground(q.x,q.y)),{I::Stone,1}));
    w.updateCover();
    assert(fabsf(w.survival.nodes.back().p.y-w.floor(q))<.001f);
    int rev=storage.revision;
    assert(housing.remove(w,builder,inv));
    w.updateCover();
    storage.update(w);
    assert(fabsf(w.survival.nodes.back().p.y-w.ground(q.x,q.y))<.001f);
    assert(fabsf(b.p.y-w.ground(b.p.x,b.p.z))<.001f);
    float y=b.p.y;
    int k=w.bed.at(b.p.xz);
    assert(k>=0);
    Mix load;
    load.amount[Loam]=w.bed.cells[k].units(.168f);
    assert(w.bed.deposit(k,load));
    w.bed.updateMeshes();
    storage.update(w);
    assert(b.p.y>y+.01f&&storage.revision>rev);
    assert(mass(w)==total);
    compareRestore(w);
}

int main() {
    for (int i=0;i<3;i++) {
        World w;
        w.scene=i;
        w.style=BedStyle::Joined;
        w.build();
        progression(w);
        transfers(w);
        w.storage={};
        w.survival.seed(w);
        multiple(w);
        groundAndFloor(w);
    }
}
