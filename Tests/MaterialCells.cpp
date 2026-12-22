#include "EdgeWear.hpp"
#include "LeafGeometry.hpp"
#include "Matter.hpp"
#include <cassert>
#include <cstdio>
#include <cstring>

using namespace sw;
using cells::Kind;

static void nearest(){
    RNG rng{194723};
    for(int trial=0;trial<1000;trial++){
        cells::Lattice field{hash32(trial)};
        V3 p{rng.range(-14,14),rng.range(-14,14),rng.range(-14,14)};
        V3 b=field.address(p);
        assert(simd_equal(field.address(field.site(b)),b));
        float d=simd_distance_squared(field.site(b),p);
        for(int x=-2;x<=2;x++)for(int y=-2;y<=2;y++)for(int z=-2;z<=2;z++){
            auto alt=b+V3{float(x),float(y),float(z)};
            assert(simd_distance_squared(field.site(alt),p)+1.e-6f>=d);
            assert(cells::mineralBond(field,b,alt,.4f)==cells::mineralBond(field,alt,b,.4f));
        }
    }
}
static std::shared_ptr<Artifact> block(Kind kind,int id=317){
    auto a=std::make_shared<Artifact>();
    a->id=id;a->seed=179;a->item=Item::Stone;a->setMass(222123);
    a->length=.05f;a->diameter=.05f;
    switch(kind){
        case Kind::Wood:a->item=Item::Log;break;
        case Kind::Cord:a->item=Item::Cord;break;
        case Kind::Plant:a->item=Item::Fibre;break;
        case Kind::Charcoal:a->matter.carbon=178230;break;
        case Kind::Ore:a->matter.ore=150000;break;
        case Kind::Iron:a->matter.iron=206701;a->matter.carbon=971;a->matter.slag=12100;break;
        case Kind::Slag:a->matter.slag=180000;break;
        default:break;
    }
    a->shape.block({},V3{.025f,.025f,.025f},0x776655,kind==Kind::Iron?Steel:Stone);
    assert(cells::kind(*a)==kind&&work::material(*a).kind==kind);
    return a;
}
static void section(Kind type){
    auto a=block(type);
    V3 n=unit(V3{.11f,1,-.03f});
    auto cut=shaping::fracture(*a,a->shape,n,.001f);
    auto again=shaping::fracture(*a,a->shape,n,.001f);
    assert(cut.ok()&&cut.bondArea>0&&cut.bondArea==again.bondArea);
    assert(cut.left.v.size()==again.left.v.size());
    assert(!memcmp(cut.left.v.data(),again.left.v.data(),cut.left.v.size()*sizeof(Vertex)));
    assert(cut.left.v.size()-cut.surfaceLeft==cut.right.v.size()-cut.surfaceRight);
    float lo=INFINITY,hi=-INFINITY;
    for(size_t i=0;i<cut.left.v.size()-cut.surfaceLeft;i++){
        auto p=shaping::xyz(cut.left.v[cut.surfaceLeft+i]);
        auto q=shaping::xyz(cut.right.v[cut.surfaceRight+i-i%3+(3-i%3)%3]);
        assert(simd_equal(p,q));
        float h=simd_dot(p,n);
        lo=std::min(lo,h);hi=std::max(hi,h);
    }
    assert(hi-lo>.0001f);
    // The two skins must each close as a single solid, including on
    // long faces where internal samples outnumber the original corners.
    double volume=0;
    for(auto* half:{&cut.left,&cut.right}){
        StoneRock region;
        assert(mineral::source(region,*half,int(half->v.size()),0,int(a->seed),false,a.get()));
        assert(region.original.v.size()==half->v.size());
        volume+=region.originalMilligrams/(1.e6*region.density);
    }
    assert(fabs(volume-shaping::volumeEstimate(a->shape))<2.e-8);
    auto origin=shaping::bounds(cut.left).mid();
    auto pieces=work::divide(a,std::move(cut));
    assert(pieces.size()==2&&stockMilligrams(pieces)==a->milligrams());
    for(auto field:{&Artifact::Composition::ore,&Artifact::Composition::iron,
                    &Artifact::Composition::carbon,&Artifact::Composition::slag})
        assert(pieces[0]->matter.*field+pieces[1]->matter.*field==a->matter.*field);
    cells::Structure parent(*a),child(*pieces[0]);
    assert(child.field.seed==parent.field.seed&&simd_equal(child.local({}),parent.local(origin)));
    assert(child.field.seed!=cells::seed(*block(type,9913)));
    printf("Material %d, peak to valley %.2f mm, %.3f J\n",int(type),1000*(hi-lo),float(again.bondArea)*work::material(*a).fractureEnergy);
}
static void loading(){
    for(auto type:{Kind::Wood,Kind::Plant,Kind::Cord}){
        auto a=block(type);
        auto tear=[&](V3 n){return work::resistance(*a,shaping::fracture(*a,a->shape,n,0));};
        assert(tear(Y)>1.25f*tear(X));
    }
    auto a=block(Kind::Rock),driver=block(Kind::Rock,415);
    float work=work::resistance(*a,shaping::fracture(*a,a->shape,X,0));
    auto part=work::separate(a,driver,X,0,work*.75f);
    assert(part.pieces.size()==1);
    auto wrong=work::separate(part.pieces.front(),driver,Y,0,work*.33f);
    assert(wrong.pieces.size()==1);
    auto finish=work::separate(part.pieces.front(),driver,X,0,work*.5f);
    assert(finish.pieces.size()==2&&fabsf(finish.spent-work*.25f)<.0001f);
}
static void wear(){
    for(auto type:{Kind::Iron,Kind::Charcoal,Kind::Slag,Kind::Ore}){
        auto a=block(type);
        MineralFracture f;
        assert(f.cut(a,{},Y*.025f,Y,-Y,.9f,StoneDriver::Pick));
        assert(!f.chips.empty()&&validArtifact(f.remnant));
        for(auto field:{&Artifact::Composition::ore,&Artifact::Composition::iron,
                        &Artifact::Composition::carbon,&Artifact::Composition::slag}){
            int64_t amount=f.remnant->matter.*field;
            for(auto& c:f.chips){
                assert(c.matter.valid(c.milligrams));
                assert(c.cellSeed==cells::seed(*a));
                amount+=c.matter.*field;
            }
            assert(amount==a->matter.*field);
        }
    }
}
static void tissues(){
    TreeLimb leaf;
    leaf.b=Y*.09f;leaf.uid=72;
    botany::Veins veins(leaf);
    for(int i=1;i<veins.count;i++){
        float u=veins.boundary(i);
        assert(u>veins.boundary(i-1)&&veins.weakest(u)==i);
        leaf.u1=u;
        assert(botany::Veins(leaf).end==i);
    }
    assert(veins.sideOffset(1)!=veins.sideOffset(-1));
    Column c;
    c.source=83;c.skin=Gravel;c.area=.001f;c.top=27000;c.subsoil=88000;
    auto top=c.bearing();
    assert(top.amount>0&&top.amount<c.top);
    auto loose=c.extract(c.top);
    auto clay=c.bearing();
    assert(clay.pressure<top.pressure);
    c.loose=loose;
    assert(c.bearing().pressure<top.pressure);
}
int main(){
    nearest();tissues();
    for(auto kind:{Kind::Wood,Kind::Plant,Kind::Cord,Kind::Rock,Kind::Ore,Kind::Charcoal,Kind::Slag,Kind::Iron})section(kind);
    loading();wear();
}
