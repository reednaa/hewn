#include "WoodAtoms.hpp"
#include "WoodDebris.hpp"
#include <cassert>
#include <cstdio>
#include <set>

using namespace sw;
struct Floor {
    struct {int revision=0;std::vector<V2> supports{V2{}};} bed;
    StoneContact stoneContact;
    float level=0;
    float ground(float x,float z)const {return level+.074f*x-.039f*z;}
};

static int64_t mass(const WoodDebris& debris) {
    int64_t mg=0;
    for (auto& chip:debris.chips) mg+=chip.milligrams;
    return mg;
}
static float gap(const Floor& floor,const WoodChip& chip) {
    float minimum=INFINITY;
    for (auto& v:chip.shape.v) {
        V3 p=chip.pose.point(shaping::xyz(v));
        minimum=std::min(minimum,p.y-woodSupport(floor,p.x,p.z));
    }
    return minimum;
}
static void compare(const WoodDebris& a,const WoodDebris& b) {
    assert(a.chips.size()==b.chips.size()&&a.active()==b.active());
    assert(a.landed.v.size()==b.landed.v.size()&&mass(a)==mass(b));
    for (size_t i=0;i<a.chips.size();i++) {
        auto& x=a.chips[i];
        auto& y=b.chips[i];
        assert(x.origin==y.origin&&x.uid==y.uid&&x.milligrams==y.milligrams&&x.atoms==y.atoms);
        assert(x.settled==y.settled&&x.age==y.age);
        assert(simd_distance(x.pose.origin,y.pose.origin)<1.e-6f);
        assert(simd_distance(x.pose.y,y.pose.y)<1.e-6f);
        assert(simd_distance(x.omega,y.omega)<1.e-6f);
    }
}

static void onRock(WoodChip chip) {
    Floor site;
    Mesh stones;
    stones.block({1,.3f,2},{1,.3f,1},0xaf9781,Stone|(1u<<16));
    site.stoneContact.build(stones);
    auto mg=chip.milligrams;
    chip.velocity=V3{};
    chip.omega={2,8,-4};
    chip.pose.origin+=Y;
    WoodDebris debris;
    debris.launch(std::move(chip));
    auto& landed=debris.chips.front();
    for (int j=0;j<960&&debris.active();j++) debris.tick(site,1.f/120);
    assert(landed.settled&&fabsf(gap(site,landed))<.00001f);
    auto p=landed.pose.point(kerf::center(landed.shape));
    assert(p.y>.60f&&p.y<.7f);
    ++site.bed.revision;
    site.bed.supports[0]=V2{-.06f,.06f};
    debris.tick(site,1.f/120);
    assert(!landed.settled&&debris.active()==1&&debris.landed.v.empty());
    for (int j=0;j<960&&debris.active();j++) debris.tick(site,1.f/120);
    assert(landed.settled&&fabsf(gap(site,landed))<.00001f);
    assert(landed.pose.point(kerf::center(landed.shape)).y<.2f&&mass(debris)==mg);
}

int main() {
    Mesh trunk;
    treeparts::record(trunk,109);
    treeparts::rod(trunk,-1,TreeRole::Trunk,{1,0,2},{1,2,2},.17f,.12f,7,0x673b24);
    auto grid=wood::lattice(trunk,0);
    std::vector<int> atoms;
    for (int i=0;i<int(grid.state.size());i++) if (grid.solid(i)) {
        V3 p=grid.center(i)-V3{1,1,2};
        if (p.x>.037f+fabsf(p.y)*.74f&&grid.erase(i)) atoms.push_back(i);
    }
    std::vector<Mesh> pieces;
    kerf::Chunks cells;
    assert(kerf::bite(trunk,0,grid,atoms,pieces,&cells)&&pieces.size()==cells.size());
    WoodDebris debris;
    Floor floor;
    RNG r{552};
    size_t vertices=0;
    std::set<int> ids;
    for (size_t i=0;i<pieces.size();i++) {
        WoodChip chip;
        chip.origin=trunk.treeId;
        chip.uid=grid.uid;
        chip.atoms=std::move(cells[i]);
        for (int id:chip.atoms) assert(grid.removed(id)&&ids.insert(id).second);
        chip.shape=std::move(pieces[i]);
        chip.milligrams=std::max(1L,lroundf(kerf::volume(chip.shape)*460.e6f));
        chip.velocity=radial(tau*r.f())*r.range(.45f,2.7f)+Y*r.range(.35f,2.21f);
        chip.omega=radial(tau*r.f())*r.range(12,51)+Y*r.range(-25,25);
        vertices+=chip.shape.v.size();
        debris.launch(std::move(chip));
    }
    assert(ids.size()==atoms.size()&&debris.active()==pieces.size());
    int64_t mg=mass(debris);
    Mesh flying;
    debris.draw(flying);
    assert(vertices==flying.v.size()&&debris.landed.v.empty());
    auto first=debris.chips.front();
    onRock(first);
    V3 body=kerf::center(first.shape);
    for (int i=0;i<12;i++) debris.tick(floor,1.f/120);
    auto& turned=debris.chips.front();
    V3 expected=first.pose.point(body)+first.velocity*.1f-Y*.04905f;
    assert(simd_distance(turned.pose.point(body),expected)<.00005f);
    assert(simd_distance(turned.pose.x,first.pose.x)>.05f);
    assert(turned.shape.v.size()==first.shape.v.size());

    WoodDebris restored;
    restored.chips=debris.chips;
    restored.rebuild();
    compare(debris,restored);
    bool mixed=false;
    for (int j=0;j<960&&debris.active();j++) {
        debris.tick(floor,1.f/120);
        restored.tick(floor,1.f/120);
        if (!mixed&&debris.active()>0&&!debris.landed.v.empty()) {
            mixed=true;
            flying.v.clear();
            debris.draw(flying);
            assert(flying.v.size()+debris.landed.v.size()==vertices);
            restored.rebuild();
            compare(debris,restored);
        }
    }
    assert(mixed&&!debris.active()&&debris.landed.v.size()==vertices);
    assert(mass(debris)==mg);
    compare(debris,restored);
    int revision=debris.revision;
    for (int i=0;i<240;i++) debris.tick(floor,1.f/120);
    assert(debris.revision==revision&&!debris.active());
    for (auto& chip:debris.chips) {
        assert(chip.settled&&fabsf(gap(floor,chip))<.00001f);
        assert(simd_distance(cross(chip.pose.x,chip.pose.y),chip.pose.z)<.00001f);
    }
    // A cut in the ground wakes the same chips. A new support surface
    // pushes them up. There is no lifetime expiry or respawn.
    floor.level-=.27f;
    ++floor.bed.revision;
    debris.tick(floor,1.f/120);
    assert(debris.active()==debris.chips.size()&&debris.landed.v.empty());
    for (int j=0;j<960&&debris.active();j++) debris.tick(floor,1.f/120);
    assert(!debris.active()&&debris.landed.v.size()==vertices);
    floor.level+=.19f;
    ++floor.bed.revision;
    debris.tick(floor,1.f/120);
    assert(!debris.active()&&mass(debris)==mg);
    for (auto& chip:debris.chips) assert(fabsf(gap(floor,chip))<.00001f);
    std::printf("  %zu actual cells, %zu airborne chips, %lld mg preserved through two landings and restore\n",
                atoms.size(),debris.chips.size(),static_cast<long long>(mg));
}
