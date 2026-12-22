#pragma once
#include "Blueprint.hpp"
#include "StoneDamage.hpp"

namespace sw::work {
struct Joint {
    ArtifactRef member,cord;
    Frame pose;
    uint64_t parent=0,bearing=0;
    V3 rest{};
    V3 pin{};
    float capacity=0,load=0,damage=0;
    bool hinge=false,open=false;
    float hydraulic=0;
};
inline float wrapRadius(const Artifact& a,const Artifact& b){
    return std::max(.006f,.5f*(a.diameter+b.diameter));
}
inline float strength(const Artifact& cord,float radius){
    float turns=cord.length/(tau*radius);
    if(turns<1.05f)return 0;
    return (1-saturate(cord.wear/pi))*cord.diameter*cord.diameter*4.6e6f*std::min(6.f,turns);
}
inline V3 nearest(const Artifact& a,V3 p){
    V3 at{};float best=INFINITY;
    auto& m=a.shape.v;
    for(size_t i=0;i<m.size();i+=3){
        V3 q=mineral::closestPoint(p,xyz(m[i]),xyz(m[i+1]),xyz(m[i+2]));
        float d=simd_distance_squared(q,p);
        if(d<best){best=d;at=q;}
    }
    return at;
}
// Cheap broad phase for long sections. Project centreline samples onto
// the actual faces so branches and uneven surfaces affect the fit.
inline float distance(const Artifact& a,Frame f,const Artifact& b,Frame g,V3& contact){
    float gap=INFINITY;
    auto test=[&](const Artifact& piece,Frame src,const Artifact& other,Frame dst){
        auto& v=piece.shape.v;
        size_t stride=std::max(size_t(1),v.size()/72);
        for(size_t i=0;i<v.size();i+=stride){
            V3 p=src.point(xyz(v[i]));
            V3 q=dst.point(nearest(other,inversePoint(dst,p)));
            float d=simd_distance(p,q);
            if(d<gap){gap=d;contact=.5f*(p+q);}
        }
    };
    test(a,f,b,g);test(b,g,a,f);
    return gap;
}
inline ArtifactRef tied(const Stock& parts,const Step& s,std::string& why){
    if(parts.size()!=3||parts[2]->item!=Item::Cord){why="Need a cord to bind these pieces";return {};}
    auto& a=*parts[0];auto& b=*parts[1];auto& tie=*parts[2];
    for(auto& part:parts)if(part->depth()>=30){why="Dismantle a nested joint first";return {};}
    auto pose=rotation(s.angles,s.at);
    V3 contact{};
    float gap=distance(a,{},b,pose,contact);
    if(gap>.022f){why="Move the two surfaces together";return {};}
    float radius=wrapRadius(a,b)+gap*.5f;
    float limit=strength(tie,radius);
    if(limit<=0){why="Cord too short to wrap this joint";return {};}
    auto out=workshop::join(Item::Assembly,parts);
    rigid(out->shape,a.shape,{});rigid(out->shape,b.shape,pose);
    workshop::binding(out->shape,tie,along(contact,Y),radius,.043f);
    out->anchor=contact;out->offset=pose.origin;out->angles=s.angles;
    out->grip=nearest(a,s.grip);
    out->jointLimit=limit*std::min(material(a).friction,material(b).friction)*2;
    out->length=bounds(out->shape).size().y;
    out->diameter=a.diameter;
    return out;
}
// Two rails hold a variable number of stalks. Reserve enough length
// to turn around both rails before using a strand as infill.
inline ArtifactRef woven(const Stock& parts,const Step& s,std::string& why){
    if(parts.size()!=size_t(s.strands+2)){why="Gather "+std::to_string(s.strands)+" fibres";return {};}
    auto& a=*parts[0];auto& b=*parts[1];
    if(material(a).kind!=Substance::Wood||material(b).kind!=Substance::Wood){
        why="Choose two wooden rails";return {};
    }
    float span=fabsf(s.at.x),height=std::min(a.length,b.length)*.83f;
    if(span<a.diameter+b.diameter||height<.05f){why="Space the rails further apart";return {};}
    auto panel=workshop::join(Item::Assembly,parts);
    float sign=s.at.x<0?-1:1;
    rigid(panel->shape,a.shape,{});rigid(panel->shape,b.shape,rotation({},X*s.at.x));
    float used=span+pi*.5f*(a.diameter+b.diameter);
    float load=0;
    for(int i=0;i<s.strands;i++){
        auto& fibre=*parts[i+2];
        if(fibre.item!=Item::Fibre||fibre.length<used){why="Bring rails closer or select longer fibres";return {};}
        float y=height*((i+.5f)/s.strands-.5f);
        float side=i%2?1.f:-1.f;
        float r0=a.diameter*.5f,r1=b.diameter*.5f;
        workshop::flexMesh(panel->shape,fibre.shape,.018f,[&](V3 p){
            float u=p.y+.5f*span;
            V3 v={u,y+p.x,side*blend(r0,r1,saturate(u/span))+p.z};
            if(u<0||u>span){
                bool right=u>span;
                float r=std::max(.002f,right?r1:r0);
                float t=std::min(pi,(right?u-span:-u)/r);
                v.x=(right?span:0)+(right?1.f:-1.f)*(r*sinf(t)-std::max(0.f,(right?u-span:-u)-pi*r));
                v.z=side*r*cosf(t)+p.z;
            }
            v.x*=sign;return v;
        });
        load+=sq(fibre.diameter)*3.e5f*(1-saturate(fibre.wear/pi));
    }
    if(load<=0){why="Replace damaged fibres";return {};}
    panel->jointLimit=load;panel->grip=nearest(a,s.grip);
    panel->anchor=panel->offset=X*s.at.x;
    panel->length=std::max(a.length,b.length);
    panel->diameter=std::max(a.diameter,b.diameter);
    return panel;
}
inline Frame opened(const Joint& j){
    if(!j.open)return j.pose;
    auto turn=rotation(Y*(pi*.5f),j.pin);
    Frame pose=j.pose;pose.origin-=j.pin;
    return combined(turn,pose);
}
struct Structure {
    std::vector<Joint> nodes;
    int revision=-1;
    int index(uint64_t id)const{
        for(int i=0;i<int(nodes.size());i++)if(nodes[i].member->id==id)return i;
        return -1;
    }
    int aim(Eye e)const{
        int result=-1;float t=3.1f;
        for(size_t i=0;i<nodes.size();++i){
            auto& j=nodes[i];auto f=opened(j);
            auto& v=j.member->shape.v;
            for(size_t k=0;k<v.size();k+=3){
                V3 a=f.point(xyz(v[k])),u=f.point(xyz(v[k+1]))-a,w=f.point(xyz(v[k+2]))-a;
                V3 dir=e.forward();
                float det=simd_dot(u,cross(dir,w));if(fabsf(det)<1.e-10f)continue;
                V3 d=e.p-a,p=cross(d,u);
                float x=simd_dot(d,cross(dir,w))/det,y=simd_dot(dir,p)/det,z=simd_dot(w,p)/det;
                if(x>=0&&y>=0&&x+y<=1&&z>=0&&z<t){t=z;result=int(i);}
            }
        }
        return result;
    }
    template<class W>float clearance(const W& w,const Joint& j,V3* base=nullptr)const{
        float low=INFINITY;
        for(auto& v:j.member->shape.v){
            V3 p=j.pose.point(xyz(v));
            float gap=p.y-w.ground(p.x,p.z);
            if(gap<low){low=gap;if(base)*base=p;}
        }
        return low;
    }
    template<class W>std::string seat(const W& w,Joint& j,const Inventory& bag,bool tieOnly=false)const{
        auto& a=*j.member;
        V3 foot{};
        float low=clearance(w,j,&foot);
        if(low<-.38f)return "Too far below ground";
        if(!tieOnly&&!j.hinge&&low<.16f){
            j.pose.origin.y-=low;
            j.capacity=std::max(80.f,1.4e6f*sq(a.diameter));
            j.pin=foot-Y*low;
            return {};
        }
        float gap=.052f;
        const Joint* parent=nullptr;
        for(auto& n:nodes){
            if(n.hinge||simd_distance(n.pose.origin,j.pose.origin)>a.length+n.member->length+.32f)continue;
            V3 q{};
            float d=distance(*n.member,n.pose,a,j.pose,q);
            if(d>=gap)continue;
            gap=d;parent=&n;j.pin=q;
        }
        if(!parent)return "Bring it against a support";
        auto cord=bag.find(Item::Cord);
        if(!cord||cord->id==a.id)return "Need a separate cord";
        j.capacity=strength(*cord,wrapRadius(a,*parent->member)+.5f*gap);
        if(j.capacity<=0)return "Select a longer cord";
        j.parent=parent->member->id;
        j.cord=cord;
        // A beam bearing directly on a second, lower support can share
        // the load without a second tie. Hinged leaves need a free sweep.
        if(!j.hinge){
            float span=.05f;
            for(auto& n:nodes){
                if(&n==parent||n.hinge||n.pose.origin.y>j.pose.origin.y||simd_distance(n.pose.origin,j.pose.origin)>a.length+n.member->length+.3f)continue;
                V3 q{};
                if(distance(*n.member,n.pose,a,j.pose,q)>.009f)continue;
                float d=simd_distance(q.xz,j.pin.xz);
                if(d>span){j.bearing=n.member->id;j.rest=q;span=d;}
            }
        }

        return {};
    }
    // Parents precede their children. Resolve reactions in reverse order,
    // then walk forwards to dislodge every descendant of a failed joint.
    template<class W>std::vector<size_t> unstable(const W& w){
        std::vector<size_t> failed;
        for(auto& j:nodes)j.load=j.hydraulic+(j.member->milligrams()+(j.cord?j.cord->milligrams():0))*9.81e-6f;
        for(auto i=nodes.rbegin();i!=nodes.rend();++i){
            auto& j=*i;
            if(int p=index(j.parent);p>=0){
                auto center=j.pose.origin.xz;
                V2 support=j.pin.xz;
                if(int second=index(j.bearing);second>=0){
                    V2 span=j.rest.xz-support;
                    float share=saturate(simd_dot(center-support,span)/std::max(.0001f,simd_length_squared(span)));
                    nodes[second].load+=j.load*share;
                    j.load*=1-share;
                    support+=span*share;
                }else j.bearing=0;
                nodes[p].load+=j.load;
                j.load*=1+simd_distance(center,support)/std::max(.03f,j.member->diameter);
            }
        }
        std::set<uint64_t> lost;
        for(size_t i=0;i<nodes.size();i++){
            auto& j=nodes[i];
            bool unsupported=j.parent?(index(j.parent)<0||lost.contains(j.parent)):clearance(w,j)>.025f;
            if constexpr(requires{w.terrain;})if(w.terrain&&!j.parent)
                unsupported|=w.ground(j.pin.x,j.pin.z)<j.pin.y-.015f;
            if(j.load+j.damage>j.capacity||unsupported){
                failed.push_back(i);lost.insert(j.member->id);
            }
        }
        // Re-evaluate the surviving graph after releasing a secondary support.
        for(auto& j:nodes)if(lost.contains(j.bearing))j.bearing=0;
        return failed;
    }
    template<class A>void archive(A& ar,bool reading){
        std::set<uint64_t> placed;
        ar.list(nodes,4096,[&](Joint& j){
            ar.specimen(j.member);
            ar.pose(j.pose);
            ar(j.parent,j.bearing,j.rest,j.pin,j.capacity,j.load,j.damage,j.hinge,j.open);
            if(j.parent)ar.specimen(j.cord);
            if((j.bearing&&!placed.contains(j.bearing))||(j.parent&&(!placed.contains(j.parent)||j.cord->item!=Item::Cord))||
               !placed.insert(j.member->id).second||j.capacity<=0||j.damage<0||
               (j.hinge&&!j.parent)||(j.open&&!j.hinge))throw std::runtime_error("Invalid structural connection");
        });
        if(reading)revision=-1;
    }
};
}
