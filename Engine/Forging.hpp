#pragma once
#include "Connections.hpp"

namespace sw::work {
// Existing hand motions have different effects when the workpiece can flow.
inline const char* forgingVerb(Op op){
    constexpr const char* labels[]={"Flatten","Draw","Taper","Dish"};
    return op<=Op::Grind?labels[int(op)]:verb(op);
}
struct Forging {
    V3 contact{},normal{},along{},across{};
    float radius=0,spread=0,pressure=0;
    Forging(const Artifact& a,const Artifact* hammer,const Step& step){
        auto box=bounds(a.shape);
        contact=nearest(a,box.mid()+box.size()*step.at);
        normal=unit(contact-box.mid());
        auto frame=rotation(step.angles);
        across=unit(cross(normal,fabsf(simd_dot(normal,frame.y))>.93f?frame.x:frame.y));
        along=unit(cross(across,normal));
        float kg=hammer?float(hammer->milligrams())*1.e-6f:.3f;
        float energy=std::min(step.effort,75*kg);
        float head=hammer?hammer->diameter:.08f;
        radius=std::clamp(head*.13f,.002f,std::max(.002f,.24f*a.length+.001f));
        spread=radius+std::min(.64f*a.diameter,.006f*sqrtf(energy));
        pressure=energy/(pi*radius*radius*.001f);
    }
    void draw(Mesh& m,const Artifact& a)const{
        for(int ring=0;ring<2;ring++){
            auto point=[&](int i){
                float t=tau*i/36;
                V3 d=along*cosf(t)+across*sinf(t);
                return nearest(a,contact+d*(ring?spread:radius))+normal*.00014f;
            };
            for(int i=0;i<36;i++)if(!ring||i%4<2){
                auto p=point(i),q=point(i+1);
                float r=ring?.00018f:.00032f;
                if(simd_distance_squared(p,q)>1.e-12f)m.rod(p,q,r,r,4,0xffffff,ring?DamageLine:ContactLine);
            }
        }
    }
    Result strike(ArtifactRef a,ArtifactRef tool,const Step& step)const{
        Result r;
        if(a->matter.temperature<640){r.why="Reheat iron in the bloomery";return r;}
        if(!tool||tool->item!=Item::Stone||tool->matter.slag||tool->matter.carbon||tool->matter.temperature>640){
            r.why="Use a cool stone or iron face";return r;
        }
        cells::Structure grains(*a);
        float yield=material(*a).hardness*grains.crossing(contact,normal).resistance;
        float strain=.32f*saturate(pressure/yield)*smooth(580,1060,a->matter.temperature);
        if(strain<.003f){r.why="Use more force or reheat the iron";return r;}
        if(a->ancestors.size()>=256){r.why="Workpiece history is full";return r;}
        auto out=std::make_shared<Artifact>(*a);
        out->ancestors.push_back(a->id);out->id=specimenId(a->id,0xf047);
        // A worked surface replaces the stress-free reference mesh.
        // Keep the existing missing volume and retire its old indices.
        out->cellSeed=grains.field.seed;
        out->mineralState.reset();
        auto& shape=out->shape;
        double volume=volumeEstimate(shape);
        auto center=bounds(shape).mid();
        for(auto& v:shape.v){
            V3 p=xyz(v),d=p-contact;
            float x=simd_dot(d,across),y=simd_dot(d,along);
            float falloff=expf(-(x*x+y*y)/sq(spread));
            float s=strain*falloff;
            float depth=simd_dot(p-center,normal);
            if(step.op==Op::Grind)p-=normal*(s*spread*.65f);
            else{
                float bias=step.op==Op::Split?.94f:step.op==Op::Scrape?.18f:.5f;
                if(step.op==Op::Scrape)s*=saturate(.6f+x/spread*(step.side?-1:1));
                p+=s*(along*(bias*y)+across*((1-bias)*x)-normal*depth);
            }
            v.x=p.x;v.y=p.y;v.z=p.z;
        }
        auto ext=bounds(shape);
        out->cellOrigin+=ext.mid();
        float scale=cbrtf(float(volume/volumeEstimate(shape)));
        if(!std::isfinite(scale)||scale<.65f||scale>1.4f){r.why="Try a lighter blow";return r;}
        for(auto& v:shape.v){
            auto p=(xyz(v)-ext.mid())*scale;
            v.x=p.x;v.y=p.y;v.z=p.z;
        }
        for(size_t i=0;i<shape.v.size();i+=3){
            auto t=&shape.v[i];
            auto n=cross(xyz(t[1])-xyz(t[0]),xyz(t[2])-xyz(t[0]));
            if(simd_length_squared(n)>1.e-21f)t[0].normal=t[1].normal=t[2].normal=Vertex::encode(unit(n));
        }
        auto size=bounds(shape).size();
        out->diameter=std::max(size.x,size.z);out->length=size.y;
        out->matter.temperature-=8+step.effort*.35f;
        auto worn=std::make_shared<Artifact>(*tool);
        worn->wear=std::min(pi,worn->wear+strain*.018f);
        r.pieces={out};r.tool=worn;r.spent=step.effort;
        return r;
    }
};
}
