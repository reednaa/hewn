#include "Archive.hpp"
#include <cassert>
#include <cstdio>
#include <set>
using namespace sw;

static size_t check(World& w){
    std::set<int> ids;
    int64_t mg=0;
    auto& r=w.stoneDamage.rocks.front();
    auto& g=r.grid;
    assert(g.paged()&&!g.pages.empty());
    for(auto& chip:w.forest.debris.chips)if(chip.mineral){
        assert(chip.origin==r.source);
        mg+=chip.milligrams;
        for(int id:chip.atoms){
            assert(g.valid(id)&&g.at(g.center(id))==id);
            assert(ids.insert(id).second);
        }
    }
    assert(mg==r.milligrams&&mg+r.remaining()==r.originalMilligrams);
    assert(std::equal(ids.begin(),ids.end(),r.removed.begin(),r.removed.end()));
    return ids.size();
}

int main(){
    std::setbuf(stdout,nullptr);
    auto one=std::make_unique<World>();
    one->style=BedStyle::Joined;one->build();
    auto& w=*one;
    StoneRock largest;
    std::set<int> known;
    int count=int(w.props.v.size());
    for(int face=0;face<count;face+=3){
        if(known.contains(face)||!mineral::usable(w.props,face))continue;
        auto p=shaping::xyz(w.props.v[face]);
        if(fabsf(p.x)>18.5f||p.z< -2.5f||p.z>23.f)continue;
        if(!std::isfinite(stoneOffset(w,w.props.v[face].attrs>>16)))continue;
        StoneRock r;
        if(!mineral::source(r,w.props,count,face,w.scene))continue;
        for(auto f:r.faces)known.insert(f.face);
        if(r.count()>largest.count())largest=std::move(r);
    }
    assert(largest.count()>INT32_MAX);
    printf("Cove rock has %lld addressable sites.\n",(long long)largest.count());
    auto pick=[&](int k){
        auto& f=largest.faces.at(k);
        auto* v=largest.original.v.data()+k*3;
        V3 a=shaping::xyz(v[0]),b=shaping::xyz(v[1]),c=shaping::xyz(v[2]);
        V3 n=face(a,b,c)*(f.reverse?-1.f:1.f);
        V3 p=(a+b+c)/3.f+Y*stoneOffset(w,largest.anchor);
        return StoneStrike{f.face,p,-n,32.f,0,StoneDriver::Pick};
    };
    for(int k:{3,9,22,28}){
        auto hit=w.stoneDamage.strike(w,pick(k));
        printf("Face %d released %d sites and %d mg in %d chips.\n",k,hit.atoms,hit.milligrams,hit.fragments);
        assert(hit.changed());
        check(w);
    }
    auto& grid=w.stoneDamage.rocks[0].grid;
    auto pages=grid.pages;
    assert(pages.size()>=4);
    mineral::Grid invalid;
    invalid.nx=grid.nx;invalid.ny=grid.ny;invalid.nz=grid.nz;
    assert(!invalid.restore({pages[0],pages[0]}));
    archive::Archive<false> saved;
    saved.minerals(w);
    auto two=std::make_unique<World>();
    two->style=w.style;two->build();
    // Test the actual loader with invalid tile coordinates and an alias.
    auto begin=reinterpret_cast<const uint8_t*>(pages.data());
    auto where=std::search(saved.out.begin(),saved.out.end(),begin,begin+pages.size()*sizeof(uint64_t));
    assert(where!=saved.out.end());
    for(uint64_t bad:{pages[1],uint64_t(1)<<63,mineral::Grid::tile(grid.nx+16,0,0)}){
        auto corrupted=saved.out;
        std::memcpy(corrupted.data()+(where-saved.out.begin()),&bad,sizeof(bad));
        bool failed=false;
        try{
            archive::Archive<true> reader{corrupted};
            reader.minerals(*two);
        }catch(const std::runtime_error&){failed=true;}
        assert(failed);
        two->stoneDamage={};
    }
    archive::Archive<true> read{saved.out};
    read.minerals(*two);
    assert(two->stoneDamage.rocks[0].grid.pages==pages);
    archive::Archive<false> again;
    again.minerals(*two);
    assert(saved.out==again.out);
    auto same=[&](){
        assert(w.props.v.size()==two->props.v.size());
        assert(!memcmp(w.props.v.data(),two->props.v.data(),w.props.v.size()*sizeof(Vertex)));
        assert(w.stoneDamage.rocks[0].removed==two->stoneDamage.rocks[0].removed);
    };
    same();
    auto hit=pick(34);
    auto a=w.stoneDamage.strike(w,hit),b=two->stoneDamage.strike(*two,hit);
    assert(a.changed()&&a.milligrams==b.milligrams&&a.atoms==b.atoms);
    same();
    auto atoms=check(w);
    printf("Verified %zu excised sites across %zu tiles, matching geometry and next strike after save.\n",atoms,grid.pages.size());
}
