#include "World.hpp"
#include <cassert>
#include <climits>
#include <cstdio>
#include <unordered_set>

using namespace sw;
using I=Item;

static int64_t milligrams(const Survival& s) {
    int64_t total=stockMilligrams(s.inv.stock());
    if (auto timber=s.inv.hauled()) total+=timber->milligrams();
    for (auto& node:s.nodes) total+=stockMilligrams(node.objects);
    return total;
}

// A rebuild from saved specimens must agree with the incremental render and
// collision geometry, including spent sources and partly gathered clusters.
static void compareRestore(const World& w,const Survival& s) {
    Survival copy;
    copy.inv=s.inv;
    copy.nodes=s.nodes;
    copy.restore(w);
    assert(copy.inv==s.inv&&milligrams(copy)==milligrams(s));
    assert(copy.mesh.v.size()==s.mesh.v.size());
    for (size_t i=0;i<s.mesh.v.size();i++) {
        const auto& a=copy.mesh.v[i];
        const auto& b=s.mesh.v[i];
        assert(a.albedo==b.albedo&&a.attrs==b.attrs&&a.normal==b.normal);
        assert(simd_distance(shaping::xyz(a),shaping::xyz(b))<.00001f);
    }
    for (auto& node:s.nodes) {
        V3 p=node.p,a,b;
        bool hit=s.trace(p+Y,p-Y,a);
        assert(hit==copy.trace(p+Y,p-Y,b));
        if (hit) assert(simd_distance(a,b)<1.e-5f);
    }
}

// Check that every result is made from just the selected inputs and every
// removed specimen is represented in at least one product's ancestry.
static void craft(Inventory& inv,Item item,int n=1) {
    auto& recipe=*recipeFor(item);
    for (int k=0;k<n;k++) {
        Inventory before=inv;
        Stock selected=inv.ingredients(item);
        assert(inv.canCraft(item)&&inv.reason(item).empty()&&!selected.empty()&&inv==before);
        assert(inv.craft(item)&&inv.grams()==before.grams());
        Stock result;
        for (auto& p:inv.of(item)) if (!before.find(p->id)) {
            assert(validArtifact(p)&&(!p->parts.empty()||!p->ancestors.empty()));
            result.push_back(p);
        }
        assert((!recipe.yield||int(result.size())==recipe.yield)&&stockMilligrams(result)==stockMilligrams(selected));
        assert(inv.find(item)==result[0]);
        for (auto& a:selected) {
            assert(!inv.find(a->id)&&!inv.canPut(a));
            assert(std::any_of(result.begin(),result.end(),[&](auto& p){return containsId(p,a->id);}));
        }
        for (auto& a:before.stock()) {
            if (std::find(selected.begin(),selected.end(),a)==selected.end()) assert(inv.find(a->id)==a||(item==I::Stone&&inv.find(a->id)->wear>a->wear));
        }
    }
}

static void transactions(const Survival& s) {
    Inventory inv;
    assert(!inv.grams()&&inv.capacity()==Inventory::handCapacity);
    assert(!inv.put(ArtifactRef{})&&!inv.put(std::make_shared<Artifact>()));
    for (const auto& r:recipes) {
        assert(!inv.canCraft(r.item)&&!inv.reason(r.item).empty());
        assert(!inv.craft(r.item)&&!inv.grams());
    }
    const auto& stones=s.nodes[1].objects;
    assert(inv.put(stones[0]));
    assert(!inv.put(stones[0])&&!inv.put(std::make_shared<Artifact>(*stones[0])));
    assert(!inv.put(Stock{stones[1],stones[1]}));
    assert(!inv.canCraft(I::Stone)&&!inv.craft(I::Stone));
    assert(!inv.reason(I::Stone).empty()&&inv.put(stones[1]));
    Inventory before=inv;
    Stock out{stones[2]};
    Cost repeated{{I::Stone,1},{I::Stone,2}};
    assert(!inv.has(repeated)&&!inv.extract(repeated,out));
    assert(!inv.extract({{I::Stone,-1}},out)&&!inv.extract({{I::Stone,INT_MAX}},out));
    assert(!inv.extract({{I::Count,1}},out)&&inv==before&&out==Stock{stones[2]});
    assert(!inv.prefer(0)&&inv.prefer(stones[1]->id));
    craft(inv,I::Stone);
    assert(inv.find(stones[0]->id)->wear>0);
    for (auto& chip:inv.of(I::Stone)) if(chip->id!=stones[0]->id)assert(containsId(chip,stones[1]->id));
    assert(!inv.put(stones[1]));

    // A haul has its own identity and is selected before any stored timber.
    Stock poles;
    for (const auto& n:s.nodes) if (n.item()==I::Log) poles.push_back(n.objects[0]);
    assert(poles.size()>=19&&inv.put(poles[0]));
    int weight=inv.grams();
    assert(!inv.haul(poles[0])&&!inv.haul(stones[1]));
    assert(inv.haul(poles[1])&&!inv.haul(poles[2])&&!inv.put(poles[1]));
    assert(inv.grams()==weight&&inv.find(I::Log)==poles[1]&&inv.count(I::Log)==2);
    assert(inv.extract({{I::Log,1}},out)&&out.back()==poles[1]&&!inv.hauled());
    assert(inv.find(I::Log)==poles[0]&&inv.grams()==weight);
    assert(inv.haul(poles[2])&&inv.releaseHaul(out)&&out.back()==poles[2]&&!inv.hauled());

    // Reordering the actual shoots changes the physical bow and its response.
    Inventory pair;
    const auto& sticks=s.nodes[0].objects;
    assert(pair.put(sticks)&&pair.put(s.nodes[2].objects));
    craft(pair,I::Cord,2);
    auto bow=[&](int a,int b) {
        Inventory bag=pair;
        assert(bag.prefer(sticks[b]->id)&&bag.prefer(sticks[a]->id));
        auto selected=bag.ingredients(I::Bow);
        assert(selected[0]==sticks[a]&&selected[1]==sticks[b]);
        craft(bag,I::Bow);
        auto made=bag.find(I::Bow);
        assert(made->parts==selected);
        return made;
    };
    auto matched=bow(1,2),mixed=bow(3,0);
    auto a=workshop::profile(matched->parts),b=workshop::profile(mixed->parts);
    assert(matched->id!=mixed->id&&a.stiffness!=b.stiffness&&a.span!=b.span);
    assert(a.efficiency>b.efficiency);
}

static void shaftSelection(const Survival& s) {
    ArtifactRef crooked;
    for (auto& node:s.nodes) if (node.item()==I::Stick) {
        int usable=0;
        for (auto& branch:node.objects) {
            if (shaftFit::check(*branch)) {
                crooked=branch;
                continue;
            }
            auto slivers=shaping::thirds(branch,I::Stick,X,true);
            assert(slivers.size()==3&&stockGrams(slivers)==branch->grams);
            for (auto& p:slivers) assert(p->length>=.97f*branch->length&&p->parts.front()==branch);
            ++usable;
        }
        assert(usable>0);
    }
    auto straight=s.nodes[0].objects[3];
    Inventory bag;
    assert(crooked&&bag.put(crooked)&&bag.put(straight));
    assert(bag.put(s.nodes[1].objects)&&bag.put(s.nodes[2].objects));
    craft(bag,I::Cord,2);
    craft(bag,I::Stone);
    Inventory before=bag;
    assert(bag.has(recipeFor(I::Arrow)->inputs)&&!bag.canCraft(I::Arrow));
    assert(!bag.reason(I::Arrow).empty()&&!bag.craft(I::Arrow)&&bag==before);
    assert(bag.prefer(straight->id)&&bag.canCraft(I::Arrow));
    craft(bag,I::Arrow);
    for (auto& arrow:bag.of(I::Arrow)) {
        auto& shaft=arrow->parts[0];
        assert(shaft->length>=.97f*straight->length&&shaft->parts.front()==straight);
    }
    assert(bag.find(I::Stick)==crooked&&bag.canCraft(I::Axe));
    Mesh root=straight->shape,twig;
    auto cut=treeparts::cutAt(root,3,.82f);
    assert(treeparts::split(root,cut,twig));
    auto tip=treeparts::toArtifact(twig,specimenId(straight->id,123));
    Inventory small;
    assert(small.put(tip)&&small.put(bag.of(I::Stone))&&small.put(bag.of(I::Cord)));
    assert(!small.canCraft(I::Axe)&&!small.craft(I::Axe)&&!small.reason(I::Axe).empty());
}

static void inspect(const World& w,Survival s) {
    assert(!s.active(-1)&&!s.inv.grams()&&!s.nodes.empty());
    assert(!s.harvest(-1,w.camera(0)));
    for (int i=0;i<itemCount;++i) {
        auto hint=s.guidance(Item(i));
        assert(!hint.empty()&&hint.size()<=42);
    }
    std::unordered_set<uint64_t> seen;
    int clearViews=0;
    for (int i=0;i<int(s.nodes.size());++i) {
        auto& n=s.nodes[i];
        assert(n.count()>0&&n.p.y>.07f);
        for (const auto& a:n.objects) {
            assert(validArtifact(a)&&seen.insert(a->id).second);
            assert(a->item==n.item()&&a->parts.empty()&&a->grams>=3);
            assert(a->length>0&&a->diameter>0&&a->flex>=0&&a->flex<=1);
            if (a->item!=I::Stick&&a->item!=I::Log) continue;
            assert(treeparts::valid(a->shape)&&a->shape.treeId==a->id);
            auto f=treeparts::frame(a->shape);
            assert(f.grams==a->grams&&f.size.length==a->length&&f.size.diameter==a->diameter);
            assert(f.size.branches>0);
            if (a->item==I::Log) assert(fitsLog(HousePart::Roof,*a));
        }
        Eye e=s.approach(w,i);
        assert(s.target(e,n.tool)==i&&!s.hint(i,n.tool).empty());
        assert(forage::clearSight(w,e.p,s.focus(i)));
        assert(simd_distance(w.constrain(e.p.xz,e.p.xz),e.p.xz)<.02f);
        int views=0;
        for (int k=0;k<16;k++) {
            V2 p=n.p.xz+radial(tau*k/16).xz*1.55f;
            Eye alternate{up(p,w.floor(p)+1.58f)};
            alternate.lookAt(s.focus(i));
            if (simd_distance(w.constrain(p,p),p)<.02f&&s.target(alternate,n.tool)==i&&
                forage::clearSight(w,alternate.p,s.focus(i))) ++views;
        }
        assert(views>=2);
        clearViews+=views;
        if (!n.solid()) continue;
        assert(fabsf(n.p.x)>2.f+n.radius()||n.p.z<5.75f-n.radius()||n.p.z>11.f+n.radius());
        if (validItem(n.tool)) {
            int rev=s.revision;
            assert(!s.harvest(i,e)&&!s.harvest(i,e,n.tool)&&s.revision==rev);
        }
    }
    assert(clearViews>int(s.nodes.size())*9);
    int id=s.nearest(w.camera(0).p,I::Stick);
    Eye away=s.approach(w,id),far=away;
    away.yaw+=pi;
    far.p-=far.forward()*5.f;
    assert(!s.harvest(id,away)&&!s.harvest(id,far)&&s.inv.grams()==0);
}

static void dropsAndTerrain(World& w,Survival s) {
    int rev=s.revision;
    s.update(w);
    assert(s.revision==rev);
    int cell=w.bed.at(s.nodes[0].p.xz);
    float y=s.nodes[0].p.y;
    assert(cell>=0);
    Mix material;
    material.amount[Loam]=w.bed.cells[cell].units(.195f);
    assert(w.bed.deposit(cell,material));
    w.bed.updateMeshes();
    s.update(w);
    assert(s.nodes[0].p.y>y+.01f&&s.revision>rev);
    auto pickup=[&](int id) {assert(s.harvest(id,s.approach(w,id)));};
    const int64_t total=milligrams(s);
    for (int id:{0,1,2}) pickup(id);
    craft(s.inv,I::Cord,4);
    craft(s.inv,I::Stone);
    craft(s.inv,I::Axe);
    craft(s.inv,I::Bow);
    craft(s.inv,I::Arrow);
    pickup(s.nearest(w.camera(0).p,I::Log));
    V3 q=up(V2{0,8},w.ground(0,8));
    auto cargo=s.inv.stock();
    assert(!s.discard(q,{I::Arrow,4})&&!s.discard(V3{NAN,0,1},{I::Arrow,1}));
    for (auto& a:cargo) {
        assert(s.drop(q,a)<0);
        assert(!s.discardId(q,a->id,V2{0,NAN})&&s.inv.find(a->id)==a);
        assert(s.discardId(q,a->id,V2{3,4})&&!s.inv.find(a->id));
        s.update(w);
        int id=int(s.nodes.size())-1;
        auto& n=s.nodes[id];
        assert(n.dropped&&n.objects==Stock{a}&&s.drop(q,a)<0);
        assert(simd_distance(n.axis,V2{.6f,.8f})<.00001f);
        assert(milligrams(s)==total);
        if (a->item==I::Log) {
            V3 hit;
            auto f=forage::restingFrame(n,*a,V2{});
            V3 center=f.origin+f.x*a->curve;
            assert(s.trace(center+Y,center-Y,hit)&&!s.trace(hit,hit,hit));
        }
        pickup(id);
        assert(s.inv.find(a->id)==a&&!s.active(id)&&milligrams(s)==total);
        assert(!s.harvest(id,w.camera(0)));
    }
    auto arrows=s.inv.of(I::Arrow);
    assert(s.discard(q,{I::Arrow,3})&&!s.inv.has(I::Arrow));
    assert(s.nodes.back().objects==arrows);
    s.update(w);
    compareRestore(w,s);
    pickup(int(s.nodes.size())-1);
    assert(s.inv.of(I::Arrow)==arrows&&milligrams(s)==total);
}

// Start empty and move only the exact objects found in this world. The house
// builder has a separate placement test. Here we fund each part in turn.
static void progression(const World& w,Survival s) {
    auto& bag=s.inv;
    const int64_t mass=milligrams(s);
    Eye eye=w.camera(0);
    int pickups=0;
    auto gather=[&](int id,Item held=I::Count) {
        assert(s.active(id));
        if (id<3) eye.lookAt(s.focus(id));
        else eye=s.approach(w,id);
        Stock source=s.nodes[id].objects;
        assert(s.target(eye,held)==id&&s.harvest(id,eye,held));
        auto& left=s.nodes[id].objects;
        int moved=int(source.size()-left.size());
        assert(moved>0&&Stock(source.begin()+moved,source.end())==left);
        for (int i=0;i<moved;i++) assert(bag.find(source[i]->id)==source[i]);
        ++pickups;
    };
    auto collect=[&](Item item,int count) {
        for (size_t k=0;k<s.nodes.size()&&!bag.has(item,count);k++) gather(s.nearest(eye.p,item));
        assert(bag.has(item,count));
    };
    for (int id:{0,1,2}) {
        gather(id);
        assert(!s.active(id)&&!s.harvest(id,eye));
    }
    craft(bag,I::Stone);
    craft(bag,I::Cord,4);
    craft(bag,I::Axe);
    craft(bag,I::Bow);
    craft(bag,I::Arrow);
    assert(bag.has(I::Axe)&&bag.has(I::Bow)&&bag.count(I::Arrow)==3);
    collect(I::Stick,6);
    collect(I::Stone,3);
    collect(I::Fibre,18);
    craft(bag,I::Cord,6);
    craft(bag,I::Pack);
    assert(bag.capacity()==Inventory::packCapacity&&!bag.canCraft(I::Pack));
    craft(bag,I::Stone,2);
    craft(bag,I::Pick);
    craft(bag,I::Spade);
    assert(bag.has(I::Spade)&&bag.has(I::Pick)&&bag.has(I::Pack));
    int outcrop=-1;
    for (int i=0;i<int(s.nodes.size());++i) if (s.nodes[i].tool==I::Pick) {outcrop=i;break;}
    assert(outcrop>=0&&!s.harvest(outcrop,s.approach(w,outcrop),I::Axe));
    assert(!s.harvest(outcrop,s.approach(w,outcrop),I::Pick));
    s.nodes[outcrop].tool=I::Count;
    gather(outcrop);
    assert(milligrams(s)==mass);
    Stock built;
    for (auto part:{HousePart::Deck,HousePart::Door,HousePart::Wall,HousePart::Window,
                    HousePart::Window,HousePart::Roof}) {
        const Cost& cost=houseCost(part);
        for (Stack stack:cost) if (stack.item==I::Cord) {
            collect(I::Fibre,2*stack.count);
            craft(bag,I::Cord,stack.count);
        }
        // Leave long members until last so the hauling slot can take the final beam.
        for (Stack stack:cost) if(stack.item!=I::Log) collect(stack.item,stack.count);
        for (Stack stack:cost) if(stack.item==I::Log) collect(stack.item,stack.count);
        if (bag.grams()-bag.find(I::Pack)->grams>Inventory::handCapacity) {
            Inventory before=bag;
            ArtifactRef out;
            assert(!bag.takeId(bag.find(I::Pack)->id,out)&&!out&&bag==before);
        }
        size_t first=built.size();
        assert(bag.extract(cost,built));
        for (size_t i=first;i<built.size();i++) assert(houseFits(part,*built[i]));
        int64_t total=stockMilligrams(built)+stockMilligrams(bag.stock());
        if(bag.hauled())total+=bag.hauled()->milligrams();
        for(auto& node:s.nodes)total+=stockMilligrams(node.objects);
        assert(total==mass);
        compareRestore(w,s);
    }
    assert(!s.active(0)&&!s.active(1)&&!s.active(2));
    std::printf("  scene %d, %zu natural sources, %d harvests, all recipes and six house parts, %d g conserved\n",
                w.scene,s.nodes.size(),pickups,int(mass/1000));
}

int main() {
    for (int scene=0;scene<3;++scene) {
        World w;
        w.scene=scene;
        w.style=BedStyle::Joined;
        w.build();
        transactions(w.survival);
        shaftSelection(w.survival);
        inspect(w,w.survival);
        progression(w,w.survival);
        dropsAndTerrain(w,w.survival);
    }
}
