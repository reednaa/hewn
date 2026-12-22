#pragma once
#include "MaterialWork.hpp"

namespace sw::workshop {
using namespace shaping;
inline Stock of(const Stock& parts,Item key){
    Stock result;
    for(auto& p:parts)if(p&&p->item==key)result.push_back(p);
    return result;
}
inline std::shared_ptr<Artifact> join(Item item,const Stock& parts){
    auto object=std::make_shared<Artifact>();
    object->item=item;
    object->parts=parts;
    uint64_t origin=0x710000u+uint32_t(item);
    object->setMass(stockMilligrams(parts));
    for(auto& source:parts){
        origin=specimenId(origin^source->id,uint32_t(item));
    }
    object->id=origin;
    object->seed=uint32_t(origin>>32);
    return object;
}

// Subdivide a source triangle only where a curved binding needs more
// vertices. The original cross section, tint and attachment follow it.
template<class F>
inline void flexMesh(Mesh& dst,const Mesh& src,float pitch,F map){
    for(size_t k=0;k<src.v.size();k+=3){
        auto* t=&src.v[k];
        V3 p[3]={xyz(t[0]),xyz(t[1]),xyz(t[2])};
        if(p[0].y>p[1].y)std::swap(p[0],p[1]);
        if(p[1].y>p[2].y)std::swap(p[1],p[2]);
        if(p[0].y>p[1].y)std::swap(p[0],p[1]);
        auto emit=[&](V3 a,V3 b,V3 c){
            dst.tri(a,b,c,t->albedo,t->attrs);
        };
        if(p[2].y-p[0].y<=pitch){
            emit(map(xyz(t[0])),map(xyz(t[1])),map(xyz(t[2])));
            continue;
        }
        V3 split=blend(p[0],p[2],(p[1].y-p[0].y)/(p[2].y-p[0].y));
        for(int tip:{0,2}){
            int n=std::clamp(int(ceilf(fabsf(p[tip].y-p[1].y)/pitch)),1,96);
            V3 a=map(p[tip]),b=a;
            for(int j=1;j<=n;j++){
                V3 c=map(blend(p[tip],p[1],float(j)/n));
                V3 d=map(blend(p[tip],split,float(j)/n));
                emit(a,d,c);if(j>1)emit(a,b,d);
                a=c;b=d;
            }
        }
    }
}
inline void binding(Mesh& dst,const Artifact& strand,Frame axis,float radius,float width){
    float length=std::max(.001f,strand.length);
    width=std::min(width,length*.8f);
    float sweep=sqrtf(std::max(0.f,length*length-width*width))/radius;
    float phase=6.28f*float(strand.seed&255)/255.f;
    flexMesh(dst,strand.shape,std::max(.015f,radius*.72f),[&](V3 p){
        float f=p.y/length,t=f*sweep+phase;
        V3 outward=axis.x*cosf(t)+axis.z*sinf(t);
        return axis.origin+outward*(radius+p.x)+axis.y*(f*width+p.z);
    });
}
inline ArtifactRef twist(const Stock& parts){
    auto c=join(Item::Cord,parts);
    const auto& a=*parts[0];const auto& b=*parts[1];
    float overlap=.16f*std::min(a.length,b.length);
    c->length=a.length+b.length-overlap;
    c->diameter=.5f*(a.diameter+b.diameter);
    c->flex=1;
    for(int k=0;k<2;k++){
        auto& fibre=*parts[k];
        float mid=(k?1:-1)*.5f*(c->length-fibre.length);
        // Splice the overlapping ends and roll the loose fibres together.
        flexMesh(c->shape,fibre.shape,.066f,[&](V3 p){
            float y=p.y+mid;
            float a=y*47.3f+k*pi;
            float radius=std::max(.001f,fibre.diameter*.29f);
            // Compress the cross section of the plant during twisting,
            // keeping the source's kinks and every strand in the splice.
            float x=radius*tanhf(p.x/std::max(.004f,fibre.diameter))+.0011f;
            float z=radius*tanhf(p.z/std::max(.004f,fibre.diameter));
            return V3{x*cosf(a)+z*sinf(a),y,z*cosf(a)-x*sinf(a)};
        });
    }
    return c;
}
inline float branchStrength(const Artifact& limb){
    // Relative bending stiffness. The second moment for a circular shaft
    // grows with radius to the fourth power. Length enters cubically.
    float ratio=std::clamp(limb.diameter/.035f,.37f,2.3f);
    float span=std::clamp(.675f/std::max(.01f,limb.length),.35f,2.25f);
    return std::clamp((1.65f-limb.flex*1.25f)*sq(sq(ratio))*span*span*span,.13f,5.2f);
}
struct BowProfile {
    float span=0,stiffness=0,capacity=0,efficiency=0,drift=0;
    float speed(const Artifact& arrow,float draw)const{
        float stroke=std::min(.78f*arrow.length,capacity);
        float pull=stroke*(.21f+.79f*saturate(draw));
        float stored=.5f*stiffness*pull*pull;
        // Limit by the arm's work. The limb match determines energy loss.
        float work=std::min(stored,136.f*pull);
        return sqrtf(2.f*work*efficiency/std::max(.001f,arrow.grams*.001f));
    }
};
inline BowProfile profile(const Stock& parts){
    auto limbs=of(parts,Item::Stick);
    auto cords=of(parts,Item::Cord);
    if(limbs.size()!=2||cords.size()!=2)return {};
    auto& a=*limbs[0];auto& b=*limbs[1];
    float k0=branchStrength(a),k1=branchStrength(b);
    float span=a.length+b.length-.105f;
    float stiffness=400.f*2*k0*k1/(k0+k1);
    float match=1-fabsf(k0-k1)/(k0+k1);
    float crooked=(a.curve-b.curve)/std::max(.12f,span);
    float stroke=std::min(span*.43f,.62f)*(.69f+.26f*(a.flex+b.flex));
    return {span,stiffness,stroke,.52f+.31f*match,std::clamp(crooked*.14f,-.025f,.025f)};
}
struct BowPose {V3 rest,nock;};
inline BowPose limbPose(const Stock& parts,float draw,float pull,Mesh* out){
    auto limbs=of(parts,Item::Stick);
    auto cords=of(parts,Item::Cord);
    if(limbs.size()!=2||cords.size()!=2)return {};
    auto& a=*limbs[0];auto& b=*limbs[1];
    float radius=std::max(.015f,.25f*(a.diameter+b.diameter));
    V3 rest{radius+.012f,.056f,0};
    V3 nock=rest+V3{-.052f*draw,-.041f*draw,.146f+pull*draw};
    V3 tips[2];
    for(int i=0;i<2;i++){
        const Artifact& limb=*limbs[i];
        float ratio=1/(.54f+branchStrength(limb));
        float angle=.26f+.22f*limb.flex+(.33f+.185f*ratio)*draw;
        float sign=i?1.f:-1.f;
        auto bent=[&](V3 p){
            float s=p.y+.5f*limb.length;
            float t=angle*s/std::max(.001f,limb.length);
            float r=limb.length/angle;
            // Circular neutral axis keeps arc length and every side fork.
            float x=p.x+sign*.49f*radius;
            return V3{x,sign*((r-p.z)*sinf(t)-.0525f),r*(1.f-cosf(t))+p.z*cosf(t)};
        };
        tips[i]=bent(V3{0,limb.length*.5f,0});
        if(out)deform(*out,limb.shape,bent);
    }
    if(out){
        binding(*out,*cords[0],along(V3{0,0,0},Y),radius*1.53f,.107f);
        auto& string=*cords[1];
        float full=simd_distance(tips[0],nock)+simd_distance(tips[1],nock);
        float ratio=simd_distance(tips[0],nock)/full;
        flexMesh(*out,string.shape,.033f,[&](V3 p){
            float s=p.y/string.length+.5f;
            V3 line=s<ratio?blend(tips[0],nock,s/ratio):blend(nock,tips[1],(s-ratio)/(1-ratio));
            return line+X*p.x+Z*p.z;
        });
    }
    return {rest,nock};
}
inline ArtifactRef bow(const Stock& parts){
    auto object=join(Item::Bow,parts);
    auto p=profile(parts);
    object->length=p.span;object->diameter=std::max(parts[0]->diameter,parts[1]->diameter);
    object->flex=p.efficiency;object->curve=p.drift;
    limbPose(parts,0,p.capacity,&object->shape);
    return object;
}
inline ArtifactRef arrow(ArtifactRef shaft,ArtifactRef point,ArtifactRef lash){
    auto a=join(Item::Arrow,{shaft,point,lash});
    a->length=shaft->length+.74f*point->length;
    float y=.5f*(shaft->length-a->length);
    a->curve=shaft->curve;
    a->diameter=shaft->diameter;
    a->flex=shaft->flex;
    rigid(a->shape,shaft->shape,along(Y*y,Y));
    rigid(a->shape,point->shape,along(Y*(a->length-point->length)*.5f,Y));
    auto frame=along(Y*(y+.5f*shaft->length-.012f),Y);
    binding(a->shape,*lash,frame,std::max(.007f,.61f*shaft->diameter),.047f);
    return a;
}
// Geometry, collision and damage all use this same mount. Losing a tip
// must not slide the remaining flake out of its lashings to compensate.
inline Frame stoneMount(Item item,float length,int i,int count,const Artifact& c){
    bool dig=item==Item::Spade;
    auto ext=bounds(c.original()).size();
    V3 axis=dig?Y:item==Item::Pick&&i==1?-X:X;
    float across=i-.5f*float(count-1);
    V3 center=Y*(.5f*length-(dig?.018f:.062f));
    if(dig)center+=X*(across*.82f*ext.x)+Y*(c.length*.33f);
    else if(item==Item::Pick)center+=axis*(i==2?.004f:.42f*c.length)+Z*(i==2?-.019f:.008f);
    else center+=X*(.35f*c.length)+Y*(across*ext.x*.72f);
    return along(center,axis,dig?X:Y);
}
inline ArtifactRef handled(Item item,const Stock& parts){
    auto grips=of(parts,Item::Stick);
    auto chips=of(parts,Item::Stone);
    auto cords=of(parts,Item::Cord);
    auto result=join(item,parts);
    const Artifact& first=*grips.front();
    result->diameter=first.diameter;
    result->curve=first.curve;
    result->flex=first.flex;
    bool dig=item==Item::Spade;
    float length=first.length;
    if(grips.size()==2)length+=grips[1]->length-.13f;
    float heel=-length*.5f;
    V3 joint{};
    for(size_t j=0;j<grips.size();j++){
        auto& stick=*grips[j];
        float side=grips.size()==1?0.f:(j?1:-1)*.205f*stick.diameter;
        V3 center=Y*(heel+.5f*stick.length)+Z*side;
        rigid(result->shape,stick.shape,along(center,Y));
        heel+=stick.length-.13f;
        if(!j)joint=Y*(heel+.065f);
    }
    float mount=.5f*length-(dig?.018f:.062f);
    float radius=.5f*grips.back()->diameter;
    float reach=0;
    for(int i=0;i<int(chips.size());i++){
        auto& c=*chips[i];
        auto pose=stoneMount(item,length,i,int(chips.size()),c);
        rigid(result->shape,c.shape,pose);
        reach=std::max(reach,c.length);
    }
    for(int j=0;j<int(cords.size());j++){
        Frame f=j==1?along(joint,Y):along(Y*mount,dig?Y:unit(V3{.47f,.8f,0}),Z);
        binding(result->shape,*cords[j],f,std::max(.021f,radius*(j==1?1.29f:1.56f)),j==1?.11f:.062f);
    }
    result->length=length+(dig?reach*.74f:0.f);
    return result;
}
inline ArtifactRef framePack(const Stock& parts){
    auto pack=join(Item::Pack,parts);
    auto sticks=of(parts,Item::Stick);
    auto flax=of(parts,Item::Fibre);
    auto cords=of(parts,Item::Cord);
    pack->length=std::max(sticks[0]->length,sticks[1]->length);
    pack->diameter=.36f;
    float width=std::min(.37f,.75f*flax[0]->length);
    for(int i=0;i<2;i++){
        float x=width*(i?-.5f:.5f);
        rigid(pack->shape,sticks[i]->shape,along(X*x,Y));
        auto& cord=*cords[i];
        float radius=cord.length/tau;
        flexMesh(pack->shape,cord.shape,.047f,[&](V3 p){
            float a=tau*p.y/cord.length;
            return V3{x+p.x,radius*sinf(a),radius*(1-cosf(a))+p.z};
        });
    }
    for(int i=0;i<int(flax.size());i++){
        auto& source=*flax[i];
        float y=(i-2.5f)*std::min(sticks[0]->length,sticks[1]->length)*.137f;
        flexMesh(pack->shape,source.shape,.056f,[&](V3 p){
            float s=p.y/source.length+.5f;
            return V3{width*(s-.5f),y+p.x,p.z-.21f*sinf(pi*s)};
        });
    }
    return pack;
}
} // namespace sw::workshop

namespace sw {
inline Stock fabricate(Item product,const Stock& inputs){
    auto get=[&](Item i){return workshop::of(inputs,i);};
    if(inputs.empty())return {};
    for(auto& p:inputs)if(!p||p->grams<=0||p->shape.v.empty())return {};
    switch(product){
        case Item::Cord:
            if(get(Item::Fibre).size()!=2)return {};
            return {workshop::twist(inputs)};
        case Item::Bow:
            if(get(Item::Stick).size()!=2||get(Item::Cord).size()!=2)return {};
            return {workshop::bow(inputs)};
        case Item::Arrow:{
            auto sticks=get(Item::Stick),flakes=get(Item::Stone),cord=get(Item::Cord);
            if(sticks.size()!=1||flakes.size()!=1||cord.size()!=1)return {};
            auto shafts=shaping::thirds(sticks[0],Item::Stick,X,true);
            auto points=shaping::thirds(flakes[0],Item::Stone,Z,false);
            auto ties=shaping::thirds(cord[0],Item::Cord,Y,false);
            if(shafts.size()!=3||points.size()!=3||ties.size()!=3)return {};
            Stock result;
            for(int j=0;j<3;j++)result.push_back(workshop::arrow(shafts[j],points[j],ties[j]));
            return result;
        }
        case Item::Axe:case Item::Pick:case Item::Spade:
            if(get(Item::Stick).size()!=(product==Item::Axe?1u:2u)||get(Item::Stone).empty()||get(Item::Cord).empty())return {};
            return {workshop::handled(product,inputs)};
        case Item::Pack:
            if(get(Item::Stick).size()!=2||get(Item::Cord).size()!=2||get(Item::Fibre).size()!=6)return {};
            return {workshop::framePack(inputs)};
        default:return {};
    }
}
}
