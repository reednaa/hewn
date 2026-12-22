#pragma once
#include "Shaping.hpp"
#include <map>
#include <bit>

namespace sw::work {
using namespace shaping;

using Substance=cells::Kind;
struct Material {
    Substance kind;
    float density, hardness, fractureEnergy, friction, modulus;
};
inline Material material(const Artifact& a){
    switch(cells::kind(a)){
        case Substance::Iron:{
            float hot=smooth(500,1100,a.matter.temperature);
            float carbon=saturate(100.f*a.matter.carbon/std::max<int64_t>(1,a.milligrams()));
            return {Substance::Iron,7850,1.6e8f*(1-.8f*hot)*(1+.45f*carbon),
                18000*(1+.45f*hot-.35f*carbon),.47f,200.e9f*(1-.5f*hot)};
        }
        case Substance::Rock:return {Substance::Rock,2500,6.e7f,1260,.61f,60.e9f};
        case Substance::Ore:return {Substance::Ore,3900,7.e7f,1480,.61f,80.e9f};
        case Substance::Slag:return {Substance::Slag,2800,4.e7f,860,.59f,48.e9f};
        case Substance::Charcoal:return {Substance::Charcoal,290,1.2e6f,125,.52f,1.e9f};
        case Substance::Wood:return {Substance::Wood,420,4.e6f,460,.48f,9.e9f};
        case Substance::Plant:return {Substance::Plant,220,2.e5f,280,.72f,1.e9f};
        case Substance::Cord:return {Substance::Cord,360,3.e5f,560,.72f,1.4e9f};
        default:return {Substance::Mixed,0,0,0,.5f,0};
    }
}
struct Measure {
    V3 center{},size{},edge{},point{};
    float wedge=pi,span=0,tip=0,inertia=0,stiffness=0;
    bool sharp()const{return wedge<1.95f && span>.003f;}
};
inline Measure measure(const Artifact& a){
    Measure m;
    auto& mesh=a.shape;
    auto box=bounds(mesh);
    m.size=box.size();
    double total=0;
    using Key=std::array<int,3>;
    auto key=[](V3 p){return Key{int(round(p.x*1e5)),int(round(p.y*1e5)),int(round(p.z*1e5))};};
    std::map<std::pair<Key,Key>,V3> edges;
    float top=box.hi.y-std::min(.004f,m.size.y*.06f);
    Extents tip;
    for(size_t i=0;i+2<mesh.v.size();i+=3){
        V3 v[]={xyz(mesh.v[i]),xyz(mesh.v[i+1]),xyz(mesh.v[i+2])};
        V3 n=cross(v[1]-v[0],v[2]-v[0]);
        float w=simd_length(n);
        if(w<1.e-11f)continue;
        n/=w;
        total+=w;
        m.center+=(v[0]+v[1]+v[2])*(w/3);
        for(int j=0;j<3;j++){
            V3 p=v[j],q=v[(j+1)%3];
            if(p.y>=top)tip.add(p);
            if((p.y>=top)!=(q.y>=top))tip.add(blend(p,q,(top-p.y)/(q.y-p.y)));
            if(a.item!=Item::Stone)continue;
            auto u=key(p),t=key(q);
            if(u>t)std::swap(u,t);
            auto [it,added]=edges.emplace(std::make_pair(u,t),n);
            if(added)continue;
            float span=simd_distance(p,q);
            float wedge=acosf(std::clamp(-simd_dot(n,it->second),-1.f,1.f));
            if(span>.003f&&wedge>.04f&&wedge<m.wedge){
                m.edge=.5f*(p+q);m.wedge=wedge;m.span=span;
            }
        }
    }
    if(total)m.center/=float(total);
    if(tip.lo.x<=tip.hi.x){m.tip=.5f*simd_length(tip.size().xz);m.point=tip.mid();}
    m.wedge=std::min(pi,m.wedge+a.wear);
    m.inertia=a.milligrams()*1.e-6f*(simd_length_squared(m.size)/12+simd_length_squared(m.center-a.grip));
    m.stiffness=material(a).modulus*pi*sq(sq(a.diameter))*.046875f/std::pow(std::max(.01f,a.length),3.f);
    return m;
}
inline Frame rotation(V3 angles,V3 origin={}){
    auto turn=[&](V3 d){
        for(int k=0;k<3;k++){
            V3 axis=k==0?X:k==1?Y:Z;
            float c=cosf(angles[k]);
            d=d*c+cross(axis,d)*sinf(angles[k])+axis*simd_dot(axis,d)*(1-c);
        }
        return d;
    };
    return {origin,turn(X),turn(Y),turn(Z)};
}
inline Stock divide(ArtifactRef src,Split cut){
    if(!cut.ok()||src->ancestors.size()>=256)return {};
    double a=volumeEstimate(cut.left),b=volumeEstimate(cut.right);
    if(a<=1.e-13||b<=1.e-13)return {};
    int64_t first=llround(src->milligrams()*(a/(a+b)));
    if(first<=0||first>=src->milligrams())return {};
    Stock out;
    auto left=src->matter;
    for(int k=0;k<2;k++){
        auto p=fragment(src,k?std::move(cut.right):std::move(cut.left),k,src->item,1);
        p->setMass(k?src->milligrams()-first:first);
        p->matter=k?left:partition(left,src->milligrams(),first);
        p->parts.clear();
        p->ancestors=src->ancestors;
        p->ancestors.push_back(src->id);
        p->diameter=std::max(bounds(p->shape).size().x,bounds(p->shape).size().z);
        p->mineralOrigin=src->mineralOrigin;
        p->wear=src->wear*.4f;
        out.push_back(p);
    }
    return out;
}
// A macroscopic fracture propagates across a section if the blow can
// pay for its new surfaces. A weaker blow stores work at the contact.
struct Result {
    Stock pieces;
    ArtifactRef tool;
    std::string why;
    float spent=0;
    explicit operator bool()const{return !pieces.empty();}
};
inline float resistance(const Artifact& a,const Split& cut){
    return float(cut.bondArea)*material(a).fractureEnergy;
}
inline float priorWork(const Artifact& a,V3 mark,V3 n){
    if(simd_distance(a.anchor,mark)>=.002f)return 0;
    if(simd_length_squared(a.damageNormal)>0&&fabsf(simd_dot(a.damageNormal,n))<.98f)return 0;
    return a.damageWork;
}
inline Result separate(ArtifactRef src,ArtifactRef tool,V3 normal,float offset,float joules,bool shaving=false){
    Result r;
    if(!src||!tool||overlaps(src,tool)||joules<=0||simd_length_squared(normal)<.5f){
        r.why="Select a separate striking tool";return r;
    }
    auto mat=material(*src);
    if(mat.kind==Substance::Mixed||material(*tool).hardness<=0){r.why="Select a solid working piece";return r;}
    normal=unit(normal);
    auto cut=fracture(*src,src->shape,normal,offset,shaving?Method::Scrape:Method::Strike);
    if(!cut.ok()){r.why="Missed the surface";return r;}
    float cost=resistance(*src,cut);
    if(cost<=0){r.why="No connected section";return r;}
    float efficiency=std::min(1.f,material(*tool).hardness/mat.hardness);
    if(shaving){
        auto edge=measure(*tool);
        if(!edge.sharp()){r.why="Find a sharper exposed edge";return r;}
        efficiency*=1-edge.wedge/pi;
    }
    float available=joules*efficiency;
    V3 plane=normal*offset;
    float prior=priorWork(*src,plane,normal);
    r.spent=std::min(std::max(0.f,cost-prior),available);
    if(available+prior<cost){
        auto cracked=std::make_shared<Artifact>(*src);
        cracked->damageWork=prior+available;cracked->anchor=plane;cracked->damageNormal=normal;
        r.pieces={cracked};r.why="Partial cut / repeat at the same place";
    }else{
        r.pieces=divide(src,std::move(cut));
        if(r.pieces.empty()){r.why="Too fine to separate";return r;}
        if(shaving&&r.pieces[0]->milligrams()<r.pieces[1]->milligrams())std::swap(r.pieces[0],r.pieces[1]);
    }
    auto worn=std::make_shared<Artifact>(*tool);
    worn->wear=std::min(pi,worn->wear+r.spent*.001f/ std::max(.01f,efficiency));
    r.tool=worn;
    return r;
}
// Keep the reference frame fixed across a series of guided blows.
// The guide fixes the rim of each section. Work spent on each actual cross section
// determines how many of them sever, including an incomplete last cut.
inline Stock knap(ArtifactRef src,ArtifactRef& hammer,std::vector<float> guides={.33f,.67f}){
    if(!src||!hammer||overlaps(src,hammer)||src->ancestors.size()>=256)return {};
    auto axis=unit(V3{.93f,.14f,.24f});
    float lo=INFINITY,hi=-INFINITY;
    for(auto& v:src->shape.v){
        float d=simd_dot(xyz(v),axis);lo=std::min(lo,d);hi=std::max(hi,d);
    }
    Mesh rest=src->shape;
    std::vector<Mesh> freed;
    auto driver=std::make_shared<Artifact>(*hammer);
    float partial=0;
    V3 mark{};
    for(auto fraction:guides){
        float offset=blend(lo,hi,fraction);
        auto cut=fracture(*src,rest,axis,offset,Method::Guided);
        if(!cut.ok())break;
        float cost=resistance(*src,cut);
        if(cost<=0)break;
        float energy=std::min(24.f,float(hammer->milligrams())*.000078f);
        mark=axis*offset;
        float prior=priorWork(*src,mark,axis);
        driver->wear=std::min(pi,driver->wear+.001f*std::min(std::max(0.f,cost-prior),energy));
        energy+=prior;
        if(energy<cost){partial=energy;break;}
        freed.push_back(std::move(cut.left));rest=std::move(cut.right);
    }
    hammer=driver;
    if(freed.empty()){
        auto after=std::make_shared<Artifact>(*src);after->damageWork=partial;after->anchor=mark;after->damageNormal=axis;
        return {after};
    }
    freed.push_back(std::move(rest));
    double total=0;
    std::vector<double> weights;
    for(auto& mesh:freed){weights.push_back(std::max(1.e-12,volumeEstimate(mesh)));total+=weights.back();}
    Stock pieces;
    int64_t remaining=src->milligrams();
    auto left=src->matter;
    if(remaining<int64_t(freed.size()))return {};
    // Retain the precision of the original weighing for whole field stock.
    int unit=src->ancestors.empty()&&src->grams>=100&&!src->extraMg?1000:1;
    for(size_t k=0;k<freed.size();k++){
        int64_t later=freed.size()-k-1;
        auto mass=later?unit*std::clamp<int64_t>(llround(weights[k]/total*(remaining/unit)),1,remaining/unit-later):remaining;
        auto mid=bounds(freed[k]).mid();
        auto p=fragment(src,std::move(freed[k]),int(k),Item::Stone,1);
        p->setMass(mass);p->matter=partition(left,remaining,mass);p->parts.clear();
        p->ancestors=src->ancestors;p->ancestors.push_back(src->id);
        p->mineralOrigin=src->mineralOrigin;
        if(!later&&partial>0){p->damageWork=partial;p->damageNormal=axis;p->anchor=mark-axis*simd_dot(axis,mid);}
        remaining-=mass;total-=weights[k];pieces.push_back(p);
    }
    return pieces;
}
}
