#include "World.hpp"
#include <cassert>
#include <cstdio>
#include <set>
#include <map>

using namespace sw;

// Use the same edge material and stroke samples as the first playable axe.
// The isolated grove below avoids scenery influencing these contact tests.
static ArtifactRef firstAxe() {
    World w;
    w.style=BedStyle::Joined;
    w.build();
    Eye eye=w.camera(0);
    auto& s=w.survival;
    for (int id:{0,1,2}) {
        eye.lookAt(s.focus(id));
        assert(s.harvest(id,eye));
    }
    for (Item key:{Item::Stone,Item::Cord,Item::Axe}) assert(s.inv.craft(key));
    return s.inv.find(Item::Axe);
}

struct Grove {
    Forest forest;
    Survival survival;
    ContactIndex rockIndex;
    Mesh props;
    struct Empty {
        bool trace(V3,V3,V3&) const {return false;}
    } housing,storage;
    struct {int revision=0;} bed;
    float level=0;
    float ground(float,float)const {return level;}
    float floor(V2)const {return level;}

    explicit Grove(uint32_t seed=478,float height=5.8f) {
        RNG r{seed};
        auto& tree=forest.trees.emplace_back();
        tree.height=height;
        tree.radius=height*.031f;
        treeparts::record(tree.shape,specimenId(311,seed));
        pine(tree.shape,r,tree.base,height,0x5d7845,2);
        forest.rebuild();
    }
    Eye view(float angle,float distance,float height,float sideways=0) const {
        auto& trunk=forest.trees[0].shape.limbs[0];
        V3 q=blend(trunk.a,trunk.b,(height-trunk.a.y)/(trunk.b.y-trunk.a.y));
        Eye e{up(q.xz+radial(angle).xz*distance,1.58f)};
        e.lookAt(q);
        e.lookAt(q+e.right()*sideways);
        return e;
    }
};

struct Swing:Actions {
    explicit Swing(const ArtifactRef& tool) {
        held=Item::Axe;
        edge.mount(*tool);
        assert(edge.tool==tool->id&&!edge.samples.empty());
    }
    WoodImpact strikeAt(const Grove& w,Eye e,float* phase=nullptr) const {
        constexpr float dt=1.f/120.f;
        for (float elapsed=.0001f;elapsed<period;elapsed+=dt) {
            float start=elapsed/period;
            auto hit=contactAt(w,e,start,(elapsed+dt)/period);
            if (!hit.valid()) continue;
            if (phase) *phase=start;
            return hit;
        }
        return {};
    }
};

static int64_t milligrams(const Forest& f) {
    int64_t grams=0,loose=0;
    for (auto& tree:f.trees) grams+=Downwood::weigh(tree.shape);
    for (auto& body:f.wood) grams+=body.grams;
    for (auto& chip:f.debris.chips) loose+=chip.milligrams;
    return grams*1000+loose;
}

struct Scar {
    V3 contact{},center{};
    float energy=0;
    int cells=0;
    std::set<int> addresses;
};
static Scar bite(const Swing& swing,float angle,float distance,float y,float sideways=0) {
    Grove w;
    auto& f=w.forest;
    const auto& shape=f.trees[0].shape;
    float initial=treeparts::volume(shape.limbs[0]);
    int64_t mass=milligrams(f);
    auto hit=swing.strikeAt(w,w.view(angle,distance,y,sideways));
    assert(hit.valid()&&hit.tree==0&&hit.contacts.size()==swing.edge.samples.size());
    assert(f.impact(hit)&&!f.last.released&&f.last.removed>0);
    assert(treeparts::valid(shape)&&shape.limbs[0].netVolume>0&&shape.grids.size()==1);
    auto& grid=shape.grids.front();
    Scar scar{hit.point,{},hit.energy,f.last.removed,{}};
    int mg=0;
    double volume=0;
    for (const auto& chip:f.debris.chips) {
        assert(chip.origin==shape.treeId&&chip.uid==grid.uid&&!chip.atoms.empty());
        assert(chip.milligrams>0&&!chip.settled&&!chip.shape.v.empty());
        assert(simd_length(chip.velocity)>0&&simd_length(chip.omega)>0);
        auto p=chip.pose.point(kerf::center(chip.shape));
        assert(simd_distance(hit.point,p)<.32f);
        for (auto cell:chip.atoms) {
            assert(grid.removed(cell)&&scar.addresses.insert(cell).second);
            // Preserve the 50 mm physical bound as the lattice is refined.
            // Every exposed source cell must also contain an actual vertex
            // of this fragment. Internal sites are surrounded on all sides.
            assert(simd_distance(p,grid.center(cell))<.05f);
            bool interior=true;
            for(int axis=0;axis<4;axis++)for(int sign:{-1,1}){
                int other=kerf::detail::neighbor(grid,cell,axis,sign);
                if(std::find(chip.atoms.begin(),chip.atoms.end(),other)==chip.atoms.end())interior=false;
            }
            auto site=kerf::detail::unitCell(grid,cell);
            assert(interior||std::any_of(chip.shape.v.begin(),chip.shape.v.end(),[&](auto& v){
                V3 q=grid.local(shaping::xyz(v))/grid.pitch;
                V3 projected=q;
                projected.y=site.y+.5f;
                if(voronoi::outside(site,projected)*grid.pitch>.000006f)return false;
                V2 at=q.xz;
                voronoi::Footprint foot(grid.iz(cell));
                float bottom=site.y+grid.endOffset(site,foot,&at);
                float top=site.y+1+grid.endOffset(site+Y,foot,&at);
                return std::max(bottom-q.y,q.y-top)*grid.pitch<=.000006f;
            }));
        }
        scar.center+=p*chip.milligrams;
        mg+=chip.milligrams;
        volume+=kerf::volume(chip.shape);
    }
    assert(mg==f.last.grams*1000&&mg>0&&milligrams(f)==mass);
    scar.center/=float(mg);
    assert(fabs(volume+shape.limbs[0].netVolume-initial)<1.e-5);
    assert(int(scar.addresses.size())==scar.cells);
    return scar;
}

static void placement(const Swing& swing) {
    auto front=bite(swing,0,.65f,.82f);
    auto back=bite(swing,pi,.65f,.82f);
    auto left=bite(swing,0,.65f,.82f,-.125f);
    auto right=bite(swing,0,.65f,.82f,.125f);
    auto high=bite(swing,0,.65f,1.18f);
    auto low=bite(swing,0,.65f,.37f);
    auto near=bite(swing,0,.55f,.82f);
    auto graze=bite(swing,0,.65f,.82f,-.175f);
    assert(front.contact.x>back.contact.x+.21f&&front.center.x>back.center.x+.12f);
    assert(high.center.y>low.center.y+.24f&&high.addresses!=low.addresses);
    assert(left.addresses!=right.addresses&&simd_distance(left.center,right.center)>.095f);
    assert(near.energy>front.energy&&graze.cells<front.cells);

    Grove w;
    auto& f=w.forest;
    int64_t mass=milligrams(f);
    int revision=f.revision;
    Eye away=w.view(0,.65f,.82f);
    away.yaw+=pi;
    for (auto eye:{away,w.view(0,2.15f,.82f)}) {
        auto miss=swing.strikeAt(w,eye);
        assert(!miss.valid()&&!f.impact(miss)&&f.revision==revision);
    }
    Eye forward=w.view(0,.65f,.82f);
    float phase=0;
    auto hit=swing.strikeAt(w,forward,&phase);
    assert(hit.valid());
    auto prior=strokePose(forward,swing.edge,phase,0);
    auto next=strokePose(forward,swing.edge,phase+1.f/(120*Actions::period),0);
    assert(!sweepEdge(w,swing.edge,next,prior,1.f/120).valid());
    assert(!sweepEdge(w,swing.edge,prior,next,5.f).valid());
    assert(milligrams(f)==mass&&f.debris.chips.empty());

    // A shallow sweep which skimmed the intact bark may entirely miss its
    // own trench. Repeating that trajectory must not charge another hit.
    bool air=false;
    for (int k=-32;k<=32&&!air;k++) {
        Grove fresh;
        auto eye=fresh.view(0,.65f,.82f,.01f*k);
        auto first=swing.strikeAt(fresh,eye);
        if (!first.valid()||!fresh.forest.impact(first)||fresh.forest.last.released) continue;
        auto second=swing.strikeAt(fresh,eye);
        if (second.valid()) continue;
        int before=fresh.forest.revision;
        assert(!fresh.forest.impact(second)&&fresh.forest.revision==before);
        assert(milligrams(fresh.forest)==mass);
        air=true;
    }
    assert(air);
}

// The same branch may now be present as several stationary or moving
// bodies. Identify the material by source uid and interval, independently
// of vector reallocation or of the new faces exposed along each break.
static void partition(const Mesh& released,const Forest& f){
    std::map<uint32_t,std::vector<const TreeLimb*>> limbs;
    std::map<uint32_t,std::vector<const WoodGrid*>> grids;
    std::set<uint64_t> bodies;
    for(auto& body:f.wood) {
        assert(body.shape.treeId==released.treeId&&bodies.insert(body.id).second);
        assert(treeparts::valid(body.shape)&&body.grams==Downwood::weigh(body.shape));
        for(auto& l:body.shape.limbs)limbs[l.uid].push_back(&l);
        for(auto& g:body.shape.grids)grids[g.uid].push_back(&g);
    }
    std::set<uint32_t> detached;
    for(auto& chip:f.debris.chips)if(chip.foliage){
        assert(chip.origin==released.treeId&&detached.insert(chip.uid).second);
        auto found=std::find_if(released.limbs.begin(),released.limbs.end(),
            [&](auto& l){return l.uid==chip.uid;});
        assert(found!=released.limbs.end()&&found->role==TreeRole::Foliage);
        assert(chip.shape.v.size()==found->count&&chip.milligrams==int(found->grams)*1000);
        assert(!limbs.contains(chip.uid));
    }
    assert(detached.size()+limbs.size()==released.limbs.size());
    for(int k=0;k<int(released.limbs.size());k++){
        auto& l=released.limbs[k];
        if(detached.contains(l.uid))continue;
        auto& fragments=limbs.at(l.uid);
        std::sort(fragments.begin(),fragments.end(),[](auto a,auto b){return a->u0<b->u0;});
        float start=l.u0;
        uint64_t grams=0;
        double volume=0;
        for(auto* piece:fragments){
            assert(piece->u0==start&&piece->role==l.role);
            start=piece->u1;
            grams+=piece->grams;
            volume+=treeparts::volume(*piece);
        }
        assert(start==l.u1&&grams==l.grams);
        assert(fabs(volume-treeparts::volume(l))<1.e-7);
        if(fragments.size()==1){
            assert(fragments.front()->count==l.count);
            continue;
        }
        auto original=wood::lattice(released,k);
        auto& regions=grids.at(l.uid);
        assert(regions.size()==fragments.size());
        for(auto* g:regions){
            assert(g->state.size()==original.state.size());
            for(int a=0;a<int(g->state.size());a++)if(g->solid(a)){
                assert(original.solid(a));
                original.state[a]=0;
            }
        }
        assert(std::none_of(original.state.begin(),original.state.end(),[](auto v){return v!=0;}));
    }
}

static void felling(const Swing& swing) {
    int fastest=100,slowest=0;
    size_t totalChips=0;
    float maximumChange=0;
    for (int i=0;i<14;i++) {
        Grove w(478+i,4.3f+.145f*i);
        auto& f=w.forest;
        auto& tree=f.trees[0];
        int64_t original=milligrams(f);
        int strokes=0;
        for (int n=0;n<80&&!tree.falling();n++) {
            float angle=(n/3&1?pi:0)+.119f*n;
            auto hit=swing.strikeAt(w,w.view(angle,.67f,.84f));
            if (hit.valid()&&f.impact(hit)) ++strokes;
            assert(milligrams(f)==original);
        }
        assert(tree.falling()&&f.wood.size()==1&&f.active==1);
        const auto released=f.wood.front().shape;
        const auto identity=f.wood.front().id;
        assert(released.treeId==tree.shape.treeId&&treeparts::valid(released));
        assert(f.wood.front().motion.fitted()&&f.wood.front().grams==Downwood::weigh(released));
        fastest=std::min(fastest,strokes);
        slowest=std::max(slowest,strokes);
        auto center=[&]{
            const auto& body=f.wood.front();
            return body.motion.center(body.pose);
        };
        V3 initial=center();
        bool free=false,rotated=false,contact=false;
        auto count=f.wood.size();
        for (int k=0;k<1800&&(f.active||f.debris.active());k++) {
            f.tick(w,1.f/120);
            auto& crown=f.wood.front();
            if (crown.bridge.ties.empty()&&!crown.resting) free=true;
            if (simd_length(crown.motion.omega)>.06f) rotated=true;
            if (crown.motion.impactImpulse>0) contact=true;
            assert(treeparts::finite(crown.pose.origin));
            if(f.wood.size()!=count){
                partition(released,f);
                count=f.wood.size();
            }
        }
        partition(released,f);
        assert(free&&rotated&&contact);
        assert(tree.cut.felled&&!tree.falling()&&f.wood.front().resting&&f.wood.front().hinge<0);
        assert(!f.active&&!f.debris.active()&&milligrams(f)==original);
        assert(initial.y>center().y+.40f);
        for(auto& body:f.wood){
            float gap=body.motion.clearance(w,body.pose);
            assert(gap>-.0035f);
            if(gap<.0035f)continue;
            // A torn fork can come to rest on another piece of timber.
            // Require a real upward contact with that sleeping support.
            std::vector<int> on;
            auto peers=f.partners(body,0);
            body.motion.supported(w,body.pose,peers,on);
            assert(std::any_of(on.begin(),on.end(),[&](int i){
                return &f.wood.at(i)!=&body&&f.wood[i].resting;
            }));
        }
        totalChips+=f.debris.chips.size();
        for (const auto& chip:f.debris.chips) assert(chip.settled);

        // Removing support wakes both the complete crown and the chips.
        auto old=center();
        w.level-=.32f;
        ++w.bed.revision;
        f.tick(w,1.f/120);
        assert(!f.wood.front().resting&&f.wood.front().motion.velocity.y<0&&f.debris.active()>0);
        for (int k=0;k<1200&&(f.active||f.debris.active());k++) f.tick(w,1.f/120);
        partition(released,f);
        auto& crown=f.wood.front();
        assert(crown.resting&&!f.debris.active()&&milligrams(f)==original);
        assert(center().y<old.y-.15f&&crown.id==identity);

        // Pickup only changes coordinates. Every surface, including the
        // notched cross section, retains its world position and identity.
        auto vertices=crown.shape.v;
        auto pose=crown.pose;
        auto& inv=w.survival.inv;
        shaping::Frame attachment{};
        assert(f.pick(0,inv,&attachment));
        auto beam=inv.hauled();
        assert(beam&&beam->id==identity&&beam->shape.v.size()==vertices.size());
        Hauling haul;
        Eye e=w.view(0,1.5f,.8f);
        haul.attach(beam,attachment,e.p);
        for (size_t k=0;k<vertices.size();k++) {
            V3 a=pose.point(shaping::xyz(vertices[k]));
            V3 b=haul.pose.point(shaping::xyz(beam->shape.v[k]));
            maximumChange=std::max(maximumChange,simd_distance(a,b));
        }
        e.p.x+=.17f;
        haul.follow(w,e);
        assert(haul.release(w)&&!inv.hauled()&&milligrams(f)==original);
        assert(f.pick(int(f.wood.size())-1,inv)&&inv.hauled()==beam);
    }
    assert(fastest<slowest&&maximumChange<.000025f);
    std::printf("  14 pines, %d to %d effective swings, %zu persistent chips, pickup error %.8f m\n",
                fastest,slowest,totalChips,maximumChange);
}

int main() {
    Swing swing(firstAxe());
    placement(swing);
    felling(swing);
}
