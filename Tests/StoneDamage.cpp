#include "StoneDamage.hpp"
#include "Contact.hpp"
#include <cassert>
#include <cstdio>
#include <cstring>
#include <set>

using namespace sw;

static bool same(const Mesh& a,const Mesh& b){
    return a.v.size()==b.v.size()&&!std::memcmp(a.v.data(),b.v.data(),a.v.size()*sizeof(Vertex));
}

struct Outcrop {
    int scene=17;
    Mesh props;
    struct {WoodDebris debris;} forest;
    struct {std::vector<V2> supports{V2{},V2{.273f,0}};} bed;
    std::vector<int> anchorCells{1};
    StoneDamage damage;
    StoneContact contact;
    ContactIndex index;
    V3 a{-1.142f,.523f,1.749f},b{1.177f,.309f,1.627f};
    float ground(float,float)const{return -.56f;}
    Outcrop(){
        RNG rng{1947};
        props.stone(rng,a,V3{.42f,.476f,.446f},0x978485);
        size_t second=props.v.size();
        props.stone(rng,b,V3{.329f,.386f,.325f},0x88776c);
        for(size_t i=second;i<props.v.size();i++)props.v[i].attrs|=1u<<16;
        indexRocks();
    }
    void indexRocks(){
        contact.build(props);
        index.build(props,0,true);
        index.shifts={stoneOffset(*this,1)};
    }
    StoneStrike aim(V3 target,V3 outward,float joules,StoneDriver driver=StoneDriver::Pick)const{
        StoneStrike hit{-1,{},-unit(outward),joules,0,driver};
        assert(index.trace(props,target-hit.motion*1.25f,target,hit.point,&hit.face));
        return hit;
    }
    StoneEffect strike(StoneStrike hit){
        auto result=damage.strike(*this,hit);
        if(result.changed())indexRocks();
        return result;
    }
    void check()const{
        for(auto& r:damage.rocks){
            std::set<int> seen;
            int64_t mg=0;
            double volume=0;
            for(auto& chip:forest.debris.chips)if(chip.origin==r.source){
                assert(chip.mineral&&!chip.foliage&&chip.milligrams>0);
                assert(!chip.atoms.empty()&&!chip.shape.v.empty());
                for(auto id:chip.atoms)assert(seen.insert(id).second);
                for(auto& v:chip.shape.v)assert(v.attrs==Stone);
                assert(treeparts::finite(kerf::center(chip.shape)));
                mg+=chip.milligrams;
                volume+=kerf::volume(chip.shape);
            }
            assert(mg==r.milligrams&&mg+r.remaining()==r.originalMilligrams);
            assert(std::equal(seen.begin(),seen.end(),r.removed.begin(),r.removed.end()));
            for(auto& v:r.skin.v)assert(v.attrs>>16==r.anchor);
            assert(fabs(kerf::volume(r.original)-kerf::volume(r.skin)-volume)<2.e-6);
            assert(fabs(volume*r.density*1.e6-mg)<1.5+mg*.00045);
        }
    }
};

// Integrate a whole small non-spherical rock, including all partial atoms.
static void shape(bool legacy=false){
    Mesh m;
    RNG rng{353};
    m.stone(rng,{2,.14f,-.93f},V3{.018f,.024f,.019f},0xc49f74);
    StoneRock rock;
    assert(mineral::source(rock,m,int(m.v.size()),6,0,legacy));
    assert(rock.face==0&&same(rock.original,m));
    auto& g=rock.grid;
    int64_t total=0;
    bool oblique=false,large=false;
    for(int id=0;id<rock.count();id++){
        auto atom=mineral::measure(rock,id);
        total+=mineral::nanograms(rock,atom);
        if(!atom.fill)continue;
        large|=atom.fill>1.01f;
        for(int j=0;j<g.axes();j++){
            int next=mineral::neighbor(g,id,j,1);
            if(next<0)continue;
            assert(mineral::neighbor(g,next,j,-1)==id);
            if(j>=3&&atom.links[2*j+1]>.003f){
                V3 n=g.normal(mineral::unitCell(g,id),j,1);
                oblique|=fabsf(n.y)>.08f&&fabsf(n.y)<.92f;
            }
            auto other=mineral::measure(rock,next);
            assert(fabsf(atom.links[2*j+1]-other.links[2*j])<1.e-5f);
        }
    }
    assert(large==!legacy&&oblique==!legacy);
    assert(std::abs((total+500000)/1000000-rock.originalMilligrams)<=1);
    Mesh sheet;
    sheet.tri({},X,Z,0xaca3a5,Stone);
    StoneRock open;
    assert(!mineral::source(open,sheet,3,0,0));
}

static void loading(){
    Outcrop w;
    auto start=w.props;
    auto hit=w.aim(w.a,Y,.06f);
    assert(w.strike(hit).work==0);
    auto& v=w.props.v;
    int k=hit.face;
    auto p=mineral::xyz(v[k]);
    auto q=mineral::xyz(v[k+1]);
    V3 n=face(p,q,mineral::xyz(v[k+2]));
    hit.motion=unit(q-p);
    hit.energy=400;
    assert(!w.strike(hit).changed());
    hit.motion=-n;
    hit.area=.05f;
    assert(!w.strike(hit).changed()&&same(start,w.props)&&w.damage.rocks.empty());

    // A repeated strike just above local yield accumulates work in
    // the touched material. It cannot damage another part of the rock.
    StoneRock base;
    assert(mineral::source(base,w.props,int(w.props.v.size()),k,w.scene));
    hit.area=.000035f;
    hit.energy=base.hardness*.45f*.0038f*hit.area+.019f;
    auto first=w.strike(hit);
    assert(first.work>0&&!first.changed()&&same(start,w.props));
    assert(w.damage.rocks.size()==1&&w.damage.rocks[0].wear.size()==1);
    auto weak=w.damage.rocks[0].wear.front();
    assert(weak.atom==base.grid.at(hit.point));
    int blows=1;
    while(w.damage.revision==0&&blows<200){w.strike(hit);blows++;}
    assert(blows>1&&w.damage.revision==1&&!w.forest.debris.chips.empty());
    w.check();
}

static void directions(){
    for(V3 n:{Y,-Y,X,-X,Z,-Z,unit(V3{-.42f,.79f,.32f})}){
        Outcrop w;
        auto h=w.aim(w.a,n,63.f);
        auto before=w.props;
        auto result=w.strike(h);
        assert(result.changed()&&result.milligrams>0&&result.fragments>0&&result.depth>0);
        assert(result.work<=h.energy&&simd_dot(result.normal,n)>.05f);
        // The second, anchored boulder is byte-identical.
        auto at=w.damage.rocks.front().original.v.size();
        assert(!std::memcmp(before.v.data()+at,w.props.v.data()+at,(before.v.size()-at)*sizeof(Vertex)));
        assert(simd_dot(w.aim(w.a,n,0).point-h.point,n)<-.00001f);
        w.check();
    }
}

static void material(){
    auto impact=[](StoneDriver driver){
        Outcrop w;
        auto hit=w.aim(w.a,Y,35.f,driver);
        auto result=w.strike(hit);
        w.check();
        return result;
    };
    auto pick=impact(StoneDriver::Pick),axe=impact(StoneDriver::Axe),wood=impact(StoneDriver::Timber);
    assert(pick.milligrams>axe.milligrams&&axe.milligrams>wood.milligrams);
}

static void replay(){
    Outcrop w;
    V3 site=w.a+X*.023f;
    float top=w.contact.height(w,site.xz,-1);
    auto first=w.aim(site,Y,195,StoneDriver::Timber);
    first.face=-1;
    auto result=w.strike(first);
    assert(result.changed()&&w.contact.height(w,site.xz,-1)<top);
    for(int i=0;i<5;i++){
        V3 b=w.b+Y*stoneOffset(w,1);
        auto h=w.aim(b,i%2?X:Y,48.f);
        assert(w.props.v[h.face].attrs>>16==1);
        // Reorient the pick to the newly exposed facet. A fixed
        // trajectory can glance off the side of the growing recess.
        auto* v=w.props.v.data()+h.face;
        h.motion=-face(mineral::xyz(v[0]),mineral::xyz(v[1]),mineral::xyz(v[2]));
        auto r=w.strike(h);
        assert(r.changed());
        auto& chip=w.forest.debris.chips.back();
        assert(chip.pose.origin.y==stoneOffset(w,1));
        w.bed.supports[1].x-=.012f;
        w.indexRocks();
        assert(w.strike(w.aim(site,Y,39.f)).changed());
    }
    w.check();
    Outcrop other;
    other.bed.supports=w.bed.supports;
    for(auto& r:w.damage.rocks){
        auto& saved=other.damage.rocks.emplace_back();
        saved.face=r.face;
        saved.milligrams=r.milligrams;
        saved.removed=r.removed;
        saved.wear=r.wear;
    }
    assert(other.damage.restore(other));
    other.indexRocks();
    assert(same(other.props,w.props));
    auto hit=w.aim(site,Y,46.f);
    auto a=w.strike(hit),b=other.strike(hit);
    assert(a.changed()&&a.milligrams==b.milligrams&&a.fragments==b.fragments);
    assert(same(other.props,w.props));
    auto& left=w.forest.debris.chips.back();
    auto& right=other.forest.debris.chips.back();
    assert(left.origin==right.origin&&left.atoms==right.atoms&&same(left.shape,right.shape));
    w.check();
    size_t count=0;
    for(auto& r:w.damage.rocks)count+=r.removed.size();
    printf("Stone passed %zu retained atom addresses in %zu mineral fragments, including an anchored and a fixed boulder.\n",
        count,w.forest.debris.chips.size());
}

// A large sea-cliff rock spans more sites than fit in a signed chip ID.
// Crossing a tile boundary must still reach the same physical neighbour.
static void wideGrid(){
    Mesh m;
    m.block({},V3{3.3f,4.2f,3.2f},0x736960,Stone);
    StoneRock rock;
    assert(mineral::source(rock,m,int(m.v.size()),0,0));
    auto& g=rock.grid;
    assert(g.paged()&&rock.count()>INT32_MAX);
    std::set<int> known;
    for(int x:{0,15,16,g.nx-1})for(int y:{0,15,16,g.ny-1})for(int z:{0,15,16,g.nz-1}){
        int id=g.cell(x,y,z);
        assert(g.valid(id)&&known.insert(id).second);
        assert(g.ix(id)==x&&g.iy(id)==y&&g.iz(id)==z&&g.at(g.center(id))==id);
        if(x==15)assert(mineral::neighbor(g,id,0,1)==g.cell(16,y,z));
        if(z==16)assert(mineral::neighbor(g,id,2,-1)==g.cell(x,y,15));
    }
    auto blank=g;
    blank.pages.clear();blank.lookup.clear();
    auto copy=blank;
    assert(copy.restore(g.pages));
    for(int id:known)assert(copy.at(g.center(id))==id);
    assert(!blank.valid(0)&&!copy.valid(-1)&&!copy.valid(INT32_MAX));
    auto reject=[&](std::vector<uint64_t> pages){
        auto bad=blank;
        assert(!bad.restore(std::move(pages)));
    };
    reject({g.pages.front(),g.pages.front()});
    reject({mineral::Grid::tile(g.nx+16,0,0)});
    reject({1ull<<63});
}

int main(){
    wideGrid();
    shape();shape(true);
    loading();
    directions();
    material();
    replay();
}
