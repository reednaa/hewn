#pragma once
#include "HousingParts.hpp"

namespace sw::houseArt {
using shaping::Frame;
constexpr float r=HousePlan::radius, eave=HousePlan::eave, doorway=HousePlan::doorHalf;
constexpr float reach=r+HousePlan::overhang, ridge=eave+.782f, skirt=eave;
constexpr float postOffset=r-.103f;

// Retain the exact world-to-specimen mapping for an impact. No nearest
// part guess is needed, even where a lashing crosses several rods.
struct Member {
    uint64_t id;
    Frame pose;
    int first,end,house,slot;
};
struct Assembly {
    Mesh& mesh;
    std::vector<Member>* members;
    int house,slot;
    Assembly(Mesh& m,std::vector<Member>* list=nullptr,int h=-1,int s=-1)
        :mesh(m),members(list),house(h),slot(s){}
    void note(const Artifact& a,const Frame& f,int first) const {
        if(members)members->push_back({a.id,f,first,int(mesh.v.size()),house,slot});
    }
    void put(const Artifact& a,const Frame& f) const {
        int start=int(mesh.v.size());
        shaping::rigid(mesh,a.shape,f);
        note(a,f,start);
    }
};

inline const Artifact& piece(const Stock& stock,Item type,int index=0) {
    for(const auto& a:stock)if(a->item==type&&index--==0)return *a;
    // A plan is validated as a complete assembly before any rendering.
    std::abort();
}
inline V3 stem(const Artifact& a,float y) {
    V3 nearest{0,y,0};
    float best=INFINITY;
    for(const auto& l:a.shape.limbs) {
        if(l.role!=TreeRole::Trunk)continue;
        float span=l.b.y-l.a.y;
        float t=fabsf(span)<1.e-7f?0.f:saturate((y-l.a.y)/span);
        V3 p=blend(l.a,l.b,t);
        float diff=fabsf(p.y-y);
        if(diff<best){best=diff;nearest=p;}
        if(diff<.0001f)break;
    }
    return nearest;
}

// A rigid fit maps the two actual shaft contacts to their seats. Searching
// the axis of the bent pole preserves the full length and all side branches.
struct Pole {
    const Artifact* source=nullptr;
    Frame frame;
    V3 at(float y)const {return frame.point(stem(*source,y));}
    V3 atPoint(V3 q)const {return at(simd_dot(q-frame.origin,frame.y));}
    V3 atHeight(float y)const{
        float t=(y-frame.origin.y)/frame.y.y;
        float range=source->length*.5f-.065f;
        t=std::clamp(t,-range,range);
        V3 q=at(t);
        return at(std::clamp(t+(y-q.y)/frame.y.y,-range,range));
    }
    float radius()const {return source->diameter*.5f;}
};
inline Frame direction(V3 origin,V3 axis,V3 brush) {
    V3 x=cross(axis,brush);
    return shaping::along(origin,axis,simd_length_squared(x)<1.e-8f?X:unit(x));
}
inline Frame match(Frame src,Frame dst){
    auto rotate=[&](V3 v){
        return dst.x*simd_dot(v,src.x)+dst.y*simd_dot(v,src.y)+dst.z*simd_dot(v,src.z);
    };
    return {dst.origin-rotate(src.origin),rotate(X),rotate(Y),rotate(Z)};
}
inline Pole spanPose(const Artifact& a,V3 left,V3 right,V3 brush) {
    float target=simd_distance(left,right);
    float lo=0,hi=.5f*a.length;
    for(int i=0;i<12;i++){
        float mid=(lo+hi)*.5f;
        if(simd_distance(stem(a,-mid),stem(a,mid))<target)lo=mid;
        else hi=mid;
    }
    V3 l=stem(a,-hi),u=stem(a,hi), d=u-l;
    Frame src=direction((l+u)*.5f,simd_length_squared(d)>1.e-8f?d:Y,Z);
    Frame dst=direction((left+right)*.5f,right-left,brush);
    return {&a,match(src,dst)};
}
inline Pole span(Assembly g,const Artifact& a,V3 left,V3 right,V3 brush) {
    Pole result=spanPose(a,left,right,brush);
    g.put(a,result.frame);
    return result;
}
inline void tie(Assembly g,const Artifact& cord,V3 q,V3 axis,float radius,float width) {
    auto f=shaping::along(q,axis);
    int start=int(g.mesh.v.size());
    workshop::binding(g.mesh,cord,f,radius,width);
    g.note(cord,f,start);
}
inline void brush(Assembly g,const Artifact& a,V3 grip,V3 axis,V3 outward,float portion) {
    Frame frame=direction(grip,axis,outward);
    frame.origin-=frame.y*(a.length*portion);
    g.put(a,frame);
}

inline V3 site(const HousePlan& p,float x,float z,int side,float h) {
    V2 q=p.world(x,z,side);
    return up(q,p.grade(q)+h);
}

// The same frames place the uprights, find the gate pivot and support
// the roof. A shift in a particular post's centreline moves all three.
inline Pole post(const HousePlan& p,int side,int k) {
    const auto& a=piece(p.stock[side+1],Item::Log,k);
    bool door=p.panels[side]==HousePart::Door;
    float s=k?1.f:-1.f;
    V3 right=up(p.right(side),0),out=up(p.front(side),0);
    V3 foot=site(p,s*(door?doorway:postOffset),r,side,-.137f);
    V3 twigs=door?right*s+out*.26f:out+right*(s*.29f);
    V3 across=up(p.right(),0);
    float offset=simd_dot(foot.xz-p.center,p.right());
    V3 axis=Y-across*(offset*(door?.073f:.143f)/r);
    if(!door)axis-=out*.031f;
    Frame frame=direction({},axis,twigs);
    frame.origin=foot-frame.direction(stem(a,-.5f*a.length));
    return {&a,frame};
}

inline void deck(Assembly g,const HousePlan& p) {
    for(int i=0;i<4;i++){
        auto* source=p.fitted(0,Item::Stone,i);
        if(!source)continue;
        const auto& rock=*source;
        auto bounds=shaping::bounds(rock.shape);
        V3 q=up(p.post(i),p.ground[i]-bounds.lo.y*.82f);
        g.put(rock,shaping::along(q,Y,up(p.right(i),0)));
    }
    for(int i=0;i<2;i++){
        float s=i?1.f:-1.f;
        auto* source=p.fitted(0,Item::Log,i);
        if(!source)continue;
        const auto& a=*source;
        float x=s*(postOffset+a.diameter*.48f);
        V3 left=site(p,x,-postOffset,0,a.diameter*.407f);
        V3 right=site(p,x,postOffset,0,a.diameter*.407f);
        // A short bucked length chocks the downhill end of its sill.
        float fraction=.93f*a.length/simd_distance(left,right);
        if(fraction<1){
            if(left.y<right.y)right=blend(left,right,fraction);
            else left=blend(right,left,fraction);
        }
        // Roll the intact sill in its seats. Side shoots should rest above
        // the soil and leave an ankle-high crossing in the middle, even
        // if this side is later chosen for a second gate.
        float best=INFINITY,obstruction=INFINITY;
        Frame chosen;
        auto seat=[&](V3 start,V3 end){
            for(int j=0;j<32;j++){
                float angle=j*tau/32;
                V3 twigs=up(p.right()*(s*cosf(angle)),sinf(angle));
                auto pose=spanPose(a,start,end,twigs).frame;
                float loss=.005f*(1.f-cosf(angle)),excess=0;
                for(const auto& limb:a.shape.limbs){
                    if(limb.role==TreeRole::Foliage)continue;
                    V3 u=pose.point(limb.a),v=pose.point(limb.b);
                    float zu=simd_dot(u.xz-p.center,p.front());
                    float zv=simd_dot(v.xz-p.center,p.front());
                    float width=HousePlan::bodyRadius+.096f+std::max(limb.r0,limb.r1);
                    bool crosses=std::min(zu,zv)<=width&&std::max(zu,zv)>=-width;
                    auto score=[&](V3 q,float radius){
                        float h=q.y-p.grade(q.xz);
                        loss+=sq(std::min(0.f,h-radius+.043f));
                        if(crosses){
                            float x=simd_dot(q.xz-p.center,p.right());
                            for(float d:{-.21f,.21f})
                                excess=std::max(excess,q.y+radius-p.grade(p.world(x+d,0))-.241f);
                        }
                    };
                    score(u,limb.r0);
                    score(v,limb.r1);
                }
                // Keep a continuous walking line across the whole stem,
                // including a fork that enters between its endpoints.
                // A clear crossing always wins over a prettier roll.
                if(excess<obstruction||(excess==obstruction&&loss<best)){
                    chosen=pose;best=loss;obstruction=excess;
                }
            }
        };
        seat(left,right);
        if(obstruction>0){
            // Reverse a forked sill, or shift the surplus length along
            // both bearings while keeping the complete stem intact.
            seat(right,left);
            float spare=.5f*(a.length-simd_distance(left,right))-.08f;
            for(float fraction:{-.5f,.5f,-1.f,1.f}){
                if(obstruction<=0||spare<=0)break;
                V3 d=unit(right-left)*(fraction*spare);
                seat(left+d,right+d);
            }
        }
        g.put(a,chosen);
    }
}

struct Gate {
    V3 pivot,hinge,x,y,z;
    float collar;
    Gate(const HousePlan& p,int side) {
        Pole upright=post(p,side,0);
        V3 mid=site(p,0,r,side,1.025f);
        V3 lower=upright.atPoint(mid-Y*.392f),upper=upright.atPoint(mid+Y*.392f);
        pivot=(lower+upper)*.5f;
        y=unit(upper-lower);
        V3 right=unit(cross(y,up(p.front(side),0))),out=cross(right,y);
        x=p.open[side]?-out:right;
        z=p.open[side]?right:out;
        float thickness=0;
        for(int k:{1,0,2})if(auto stick=p.fitted(side+1,Item::Stick,k)){thickness=stick->diameter;break;}
        collar=upright.radius()+thickness*.64f;
        hinge=pivot-z*collar;
    }
    Frame rail(const Artifact& a,int k)const {
        // All three bars pivot together at the same edge. Unequal sticks
        // leave visibly unequal ends past the second binding.
        return direction(hinge+x*(a.length*.5f-.018f)+y*(.392f*(k-1)),x,z);
    }
};
inline V3 gateTarget(const HousePlan& p,int side) {
    int k=p.fitted(side+1,Item::Stick,1)?1:p.fitted(side+1,Item::Stick,0)?0:2;
    auto* stick=p.fitted(side+1,Item::Stick,k);
    if(!stick)return {};
    const auto& a=*stick;
    Gate gate(p,side);
    auto frame=gate.rail(a,k);
    V3 target{};
    float best=INFINITY;
    for(size_t j=0;j<a.shape.v.size();j+=3){
        V3 q=(shaping::xyz(a.shape.v[j])+shaping::xyz(a.shape.v[j+1])+shaping::xyz(a.shape.v[j+2]))/3.f;
        float d=simd_length_squared(q);
        if(d<best){target=frame.point(q);best=d;}
    }
    return target;
}
inline void gate(Assembly g,const HousePlan& p,int side) {
    if(!p.gate(side))return;
    Gate gate(p,side);
    float shortBar=INFINITY;
    for(int i=0;i<3;i++){
        auto* source=p.fitted(side+1,Item::Stick,i);
        if(!source)continue;
        const auto& stick=*source;
        shortBar=std::min(shortBar,stick.length);
        g.put(stick,gate.rail(stick,i));
    }
    tie(g,*p.fitted(side+1,Item::Cord),gate.pivot,gate.y,gate.collar+.008f,.835f);
    if(auto cord=p.fitted(side+1,Item::Cord,1))
        tie(g,*cord,gate.hinge+gate.x*(shortBar-.106f),gate.y,.023f,.832f);
    for(int k=0;k<3;k++){
        auto* source=p.fitted(side+1,Item::Fibre,k);
        if(!source)continue;
        const auto& flax=*source;
        float along=(shortBar-.07f)*(.21f+.292f*k);
        V3 grip=gate.hinge+gate.x*along+gate.z*.018f;
        brush(g,flax,grip,gate.y+gate.x*((k-1)*.086f),gate.z,k==1?-.29f:.19f);
    }
}

struct Course {
    const Stock& stock;
    int first;
    Course(const HousePlan& p,int slot,int layer)
        : stock(p.stock[slot]),first(p.baseCount(slot)+layer*3) {}
    const Artifact& branch(int i)const{return *stock[first+i];}
    const Artifact& cord()const{return *stock[first+2];}
};

// Estimate which parts of the floor still see sky. This temporary mask
// is used only to orient a new bough. Rain and impacts still query the
// actual triangles, including the holes between individual leaves.
struct RoofGaps {
    static constexpr int n=48;
    using Mask=std::array<uint64_t,n>;
    Mask used{};
    V2 center,x,z;
    float low;
    explicit RoofGaps(const HousePlan& p):center(p.center),x(p.right(0)),z(p.front(0)),low(p.level+1.74f){}
    V2 project(V3 v)const{
        auto d=v.xz-center;
        return V2{simd_dot(d,x),simd_dot(d,z)}*(n/(2*r))+(n-1)*.5f;
    }
    Mask shadow(const Mesh& m,size_t first,const Frame& frame)const{
        Mask mask{};
        for(size_t j=first;j+2<m.v.size();j+=3){
            V3 a=frame.point(shaping::xyz(m.v[j])),b=frame.point(shaping::xyz(m.v[j+1])),
               c=frame.point(shaping::xyz(m.v[j+2]));
            if(std::max({a.y,b.y,c.y})<low)continue;
            V2 p=project(a),q=project(b),s=project(c);
            V2 lo=simd_min(p,simd_min(q,s)),hi=simd_max(p,simd_max(q,s));
            int x0=int(ceilf(std::max(0.f,lo.x))),x1=int(std::min(float(n-1),hi.x));
            int z0=int(ceilf(std::max(0.f,lo.y))),z1=int(std::min(float(n-1),hi.y));
            if(x1<x0||z1<z0)continue;
            auto cross2=[](V2 u,V2 v){return u.x*v.y-u.y*v.x;};
            V2 u=q-p,v=s-p;
            float det=cross2(u,v);
            if(fabsf(det)<1.e-6f)continue;
            u/=det;v/=det;
            for(int k=z0;k<=z1;k++){
                V2 d=V2{float(x0),float(k)}-p;
                float f=cross2(d,v),g=cross2(u,d);
                for(int i=x0;i<=x1;i++,f+=v.y,g-=u.y)
                    if(f>=0&&g>=0&&f+g<=1)mask[k]|=uint64_t(1)<<i;
            }
        }
        return mask;
    }
    Frame fit(const Mesh& m,Frame source,Frame dst){
        Frame best;
        Mask fill{};
        int high=-1;
        // Roll about the original stem with the same point against the
        // same rail. Earlier courses stay put as more material is added.
        for(int i=0;i<12;i++){
            float t=i*tau/12,c=cosf(t),s=sinf(t);
            Frame f=match(source,{dst.origin,dst.x*c+dst.z*s,dst.y,dst.z*c-dst.x*s});
            Mask candidate=shadow(m,0,f);
            int score=0;
            for(int j=0;j<n;j++)score+=std::popcount(candidate[j]&~used[j]);
            if(score>high){best=f;fill=candidate;high=score;}
        }
        for(int j=0;j<n;j++)used[j]|=fill[j];
        return best;
    }
};

// Seat a point on the offshoot's own bent stem at an actual rail. The
// requested tip is only a direction and an approximate reach. A short
// branch leaves daylight, and a long butt sticks out beyond its lashing.
inline void bough(Assembly g,const Artifact& a,V3 seat,V3 desired,V3 normal,float gripFraction=0,RoofGaps* gaps=nullptr){
    const auto& limbs=a.shape.limbs;
    V3 d=desired-seat;
    float reach=std::clamp(simd_length(d),a.length*gripFraction,a.length*.91f);
    V3 grip=limbs[0].a,tip=limbs[0].b;
    int last=0;
    for(int k=1;k<int(limbs.size());k++)if(limbs[k].role==TreeRole::Extension&&limbs[k].parent==last){
        last=k; tip=limbs[k].b;
    }
    float remaining=reach;
    for(int k=last;k>=0;k=limbs[k].parent) {
        const auto& l=limbs[k];
        float length=simd_distance(l.a,l.b);
        if(remaining<length){
            grip=blend(l.b,l.a,remaining/length);
            break;
        }
        remaining-=length;
        if(l.parent>=k)break;
    }
    Frame local=direction(tip,tip-grip,Z);
    // Roll the widest part of the crown across the gap. The brighter
    // side of the real spray faces outward, as it did before the fall.
    V3 exposed=Z;
    {
        float xx=0,zz=0,xz=0;
        V3 light{};
        float brightness=0,total=0;
        V3 center{};
        for(const auto& limb:limbs)if(limb.role==TreeRole::Foliage){
            for(unsigned j=limb.first;j<limb.first+limb.count;j+=3){
                const auto& v=a.shape.v[j];
                if((v.attrs&255)!=Leaf)continue;
                V3 delta=shaping::xyz(v)-tip;
                float lum=simd_dot(rgb(v.albedo),V3{.25f,.68f,.07f});
                light+=delta*lum;
                brightness+=lum;total+=1;
                center+=delta;
                float u=simd_dot(delta,local.x),w=simd_dot(delta,local.z);
                xx+=u*u;zz+=w*w;xz+=u*w;
            }
        }
        float turn=.5f*atan2f(2*xz,xx-zz);
        exposed=local.z*cosf(turn)-local.x*sinf(turn);
        if(total>0&&simd_dot(exposed,light-center*(brightness/total))<0)exposed=-exposed;
    }
    Frame source=direction(grip,tip-grip,exposed);
    Frame destination=direction(seat,d,normal);
    g.put(a,gaps?gaps->fit(a.shape,source,destination):match(source,destination));
}

inline void coverPanel(Assembly g,const HousePlan& p,int side,const Pole& low,const Pole* high=nullptr){
    int slot=side+1;
    auto kind=p.panels[side];
    V3 out=up(p.front(side),0);
    for(int layer=0;layer<p.courses(slot);layer++){
        Course course(p,slot,layer);
        for(int i=0;i<2;i++){
            float s=i?1.f:-1.f;
            const auto& stem=course.branch(i);
            Pole rest=i&&high?*high:low;
            V3 grip,normal=out;
            float target,height,depth;
            if(kind==HousePart::Door){
                rest=post(p,side,i);
                grip=rest.atHeight(site(p,doorway*s,r,side,1.355f).y);
                normal=up(p.right(side),0)*s;
                target=s*1.128f;
                depth=r-.54f;
                height=.68f;
            }else if(kind==HousePart::Window){
                grip=rest.at(s*(layer?.825f:.294f));
                normal=-out;
                target=s*(layer?.89f:.512f);
                depth=r-.12f;
                height=layer?1.611f:.302f;
            }else{
                target=layer==0?0:layer==1?-.767f:.767f;
                grip=rest.at(target*.82f+.094f*s);
                depth=r+.098f;
                height=i?1.805f:.326f;
            }
            V3 seat=grip+normal*(rest.radius()+.26f*stem.diameter);
            V3 tip=site(p,target,depth,side,height);
            tip.y=blend(tip.y,p.level+height,.27f);
            // Tie a long stem close to its butt at the entrance. The tip
            // then projects outwards and the butt stays out of the aisle.
            bough(g,stem,seat,tip,out,kind==HousePart::Door?.883f:0.f);
            if(i==(layer&1))tie(g,course.cord(),grip+normal*.024f,rest.frame.y,
                                   rest.radius()+stem.diameter*.48f,.173f);
        }
    }
}

inline Pole header(const HousePlan& p,int side){
    V3 out=up(p.front(side),0);
    Pole a=post(p,side,0),b=post(p,side,1);
    const auto& source=piece(p.stock[side+1],Item::Log,2);
    float h=site(p,0,r,side,2.034f).y;
    auto point=[&](const Pole& post){
        return post.atHeight(h)+out*(.75f*post.radius()+.315f*source.diameter);
    };
    return spanPose(source,point(a),point(b),Y+out*.51f);
}

inline void panel(Assembly g,const HousePlan& p,int side) {
    HousePart kind=p.panels[side];
    if(kind==HousePart::Empty)return;
    const auto& stock=p.stock[side+1];
    V3 right=up(p.right(side),0), out=up(p.front(side),0);
    float offset=kind==HousePart::Door?doorway:postOffset;
    Pole posts[2]={post(p,side,0),post(p,side,1)};
    for(const auto& upright:posts)g.put(*upright.source,upright.frame);
    auto crossbar=[&](int index,float h,V3 direction) {
        const auto& log=piece(stock,Item::Log,index);
        V3 seats[2];
        for(int i=0;i<2;i++){
            V3 q=site(p,(i?offset:-offset),r,side,h);
            seats[i]=posts[i].atHeight(q.y)+out*(.75f*posts[i].radius()+.315f*log.diameter);
        }
        return span(g,log,seats[0],seats[1],direction);
    };
    if(kind==HousePart::Door){
        Pole lintel=header(p,side);
        g.put(*lintel.source,lintel.frame);
        gate(g,p,side);
        coverPanel(g,p,side,lintel);
    }else if(kind==HousePart::Window){
        Pole sill=crossbar(2,.925f,out-Y*.44f);
        for(int i=0;i<2;i++){
            auto* source=p.fitted(side+1,Item::Stick,i);
            if(!source)continue;
            const auto& stick=*source;
            V3 grip=sill.at(i?.44f:-.44f)+out*(sill.radius()*.55f);
            brush(g,stick,grip,Y+right*((i?1.f:-1.f)*.12f),out,-.37f);
        }
        for(int i=0;i<5;i++){
            auto* source=p.fitted(side+1,Item::Fibre,i);
            if(!source)continue;
            const auto& flax=*source;
            float x=(i-2)*.168f;
            brush(g,flax,sill.at(x),-Y+right*(x*.4f)+out*.16f,out,-.293f);
        }
        if(auto cord=p.fitted(side+1,Item::Cord))
            tie(g,*cord,sill.at(-.44f),sill.frame.y,sill.radius()+.018f,.12f);
        coverPanel(g,p,side,sill);
    }else{
        Pole rail=crossbar(2,.756f,out-Y*.35f);
        Pole rail2=crossbar(3,1.445f,out+Y*.18f);
        for(int i=0;i<6;i++){
            auto* source=p.fitted(side+1,Item::Fibre,i);
            if(!source)continue;
            const auto& flax=*source;
            float x=(i-2.5f)*.19f;
            V3 top=rail2.at(x),base=rail.at(x+(i%2?.078f:-.078f));
            brush(g,flax,top,base-top,out,-.427f);
        }
        for(int k=0;k<2;k++){
            const Pole& beam=k?rail2:rail;
            V3 grip=beam.atPoint(posts[k].frame.origin);
            if(auto cord=p.fitted(side+1,Item::Cord,k))
                tie(g,*cord,grip,beam.frame.y,beam.radius()+.019f,.156f);
        }
        coverPanel(g,p,side,rail,&rail2);
    }
}

// Match the end of each brace to the opposite brace at the peak and
// to its own spot on the lintel. The butt retains all surplus length.
inline Pole brace(Assembly g,const Artifact& a,V3 shoulder,V3 apex,V3 brush){
    float target=simd_distance(shoulder,apex);
    float top=a.length*.5f-.171f;
    V3 b=stem(a,top);
    float lo=-a.length*.5f,hi=top;
    for(int i=0;i<13;i++){
        float t=.5f*(lo+hi);
        if(simd_distance(stem(a,t),b)>target)lo=t;else hi=t;
    }
    V3 l=stem(a,lo);
    Frame posed=match(direction(l,b-l,Z),direction(shoulder,apex-shoulder,brush));
    g.put(a,posed);
    return {&a,posed};
}
inline int roofSide(const HousePlan& p){
    int side=p.gable;
    if(p.panels[side]!=HousePart::Door&&p.panels[side+2]==HousePart::Door)side+=2;
    return side;
}
inline bool pitched(const HousePlan& p,int side){
    return p.panels[side]==HousePart::Door&&p.panels[(side+2)&3]!=HousePart::Empty;
}

// While the ends of a shelter are still open, straddle either available
// pair of opposing frames with two supports for the longitudinal poles.
inline void openRoof(Assembly g,const HousePlan& p,int side,Pole* supports,Pole* raised){
    const auto& stock=p.stock[5];
    V3 x=up(p.right(side),0),z=up(p.front(side),0);
    bool across=p.panels[side]!=HousePart::Empty&&p.panels[(side+2)&3]!=HousePart::Empty;
    for(int i=0;i<2;i++){
        float sign=i?1.f:-1.f;
        const auto& beam=piece(stock,Item::Log,i);
        V3 seats[2];
        for(int k=0;k<2;k++){
            int wall=across?(side+(i?0:2))&3:(side+(k?1:3))&3;
            int index=across?(i?k:1-k):(k?1-i:i);
            Pole bearing=post(p,wall,index);
            V3 q=bearing.at(0);
            q.y=blend(p.grade(q.xz),p.level,.36f)+eave+.08f*sign+.285f;
            seats[k]=bearing.atPoint(q)-z*sign*(bearing.radius()+beam.diameter*.5f)*.79f;
        }
        supports[i]=span(g,beam,seats[0],seats[1],Y-z*(sign*.39f));
    }
    // Two boughs rest across opposing frames. Aim their sprays inward
    // and overlap the stem ends over the centre, retaining the canopy gaps.
    for(int i=0;i<2;i++){
        float sign=i?1.f:-1.f;
        float at=sign*.29f;
        const Artifact& pole=piece(stock,Item::Log,i+2);
        auto seat=[&](const Pole& b){
            return b.at(at)+Y*(b.radius()+.455f*pole.diameter);
        };
        raised[i]=span(g,pole,seat(supports[0]),seat(supports[1]),Y*.64f-x*sign);
    }
}

// First lash the main courses, then fill the exposed gaps with four
// additional pairs. Each layer still requires two boughs and its cord.
inline float roofRow(int layer){
    constexpr float rows[]={.34f,1.028f,.77f,.087f};
    return (layer&1?1.f:-1.f)*rows[std::clamp(layer/2,0,3)];
}
inline void roof(Assembly g,const HousePlan& p) {
    size_t first=g.mesh.v.size();
    const Stock& stock=p.stock[5];
    int side=roofSide(p);
    V3 x=up(p.right(side),0),z=up(p.front(side),0);
    Pole supports[2],raised[2],lintel;
    bool gable=pitched(p,side);
    float entry=site(p,0,r,side,0).y;
    float peak=entry+ridge;
    if(gable){
        lintel=header(p,side);
        for(int k=0;k<2;k++){
            float s=k?1.f:-1.f;
            const auto& beam=piece(stock,Item::Log,k);
            const auto& top=piece(stock,Item::Log,k+2);
            V3 ends[2];
            for(int j=0;j<2;j++){
                Pole bearing=post(p,(side+(j?0:2))&3,j?k:1-k);
                float h=blend(p.grade(bearing.at(0).xz),p.level,.52f)+2.735f;
                ends[j]=bearing.atHeight(h)-x*s*(bearing.radius()+top.diameter*.5f)*.78f;
            }
            raised[k]=span(g,top,ends[0],ends[1],Y*.63f+x*s);
            V3 shoulder=lintel.at(s*.499f)+z*(lintel.radius()+.5f*beam.diameter)*.87f;
            V3 apex=up(p.world(0,r+.155f+s*.031f,side),peak);
            supports[k]=brace(g,beam,shoulder,apex,x*s+Y*.44f+z*.07f);
        }
    }else openRoof(g,p,side,supports,raised);

    // Cross the ridge rails with whole flax. A pitched frame reserves six
    // of those stems for a fan of seed heads above the threshold.
    for(int i=0;i<18;i++){
        auto* source=p.fitted(5,Item::Fibre,i);
        if(!source)continue;
        const Artifact& stalk=*source;
        if(gable&&i>=12){
            float off=(i-14.5f)*.152f;
            V3 grip=lintel.at(off)+z*.021f;
            brush(g,stalk,grip,Y-x*off*.906f+z*.27f,z,-.374f);
            continue;
        }
        float t=gable?(i-5.5f)*.182f:(i-8.5f)*.114f;
        int left=i&1;
        V3 a=raised[left].at(t)+Y*raised[left].radius();
        V3 b=raised[1-left].at(t)+Y*raised[1-left].radius();
        brush(g,stalk,a,b-a,Y,-.397f);
    }
    for(int i=0;i<3;i++){
        const auto& b=gable?supports[i%2]:raised[i%2];
        V3 grip=gable?b.atPoint(i<2?site(p,(i?1.f:-1.f)*doorway,r,side,2.03f):
                    up(p.world(0,r,side),peak)):b.atPoint(supports[i/2].frame.origin);
        if(auto cord=p.fitted(5,Item::Cord,i))
            tie(g,*cord,grip,b.frame.y,b.radius()+.028f,.141f);
    }
    RoofGaps gaps(p);
    if(p.courses(5))gaps.used=gaps.shadow(g.mesh,first,{});
    for(int layer=0;layer<p.courses(5);layer++){
        Course course(p,5,layer);
        for(int k=0;k<2;k++){
            float s=k?1.f:-1.f;
            const auto& stem=course.branch(k);
            float along=roofRow(layer);
            Pole rest=raised[k];
            V3 grip=rest.at(along+s*.052f),normal=Y;
            V3 tip=site(p,s*.676f,along,side,eave+.074f);
            if(gable&&layer==3){
                rest=supports[k];
                grip=rest.atPoint(site(p,s*.77f,r,side,1.74f));
                normal=-z;
                tip=site(p,s*.48f,r-.365f,side,2.66f);
            }else if(gable&&layer==2){
                rest=post(p,(side+2)&3,1-k);
                grip=rest.atHeight(p.level+1.832f);
                normal=z;
                tip=site(p,s*.4f,-.957f,side,2.613f);
            }else if(gable){
                tip=site(p,s*.49f,along,side,eave+.242f);
                tip.y=blend(tip.y,p.level+eave+.192f,.36f);
            }
            V3 seat=grip+normal*(rest.radius()+stem.diameter*.28f);
            bough(g,stem,seat,tip,Y,0,&gaps);
            if(k==(layer&1))tie(g,course.cord(),grip+normal*.024f,rest.frame.y,
                                    rest.radius()+stem.diameter*.46f,.136f);
        }
    }
}

// Lines belong only to the temporary plan. They never enter the house's
// solid mesh, contact index, save file or salvage bill.
inline void laceGuide(Mesh& g,const HousePlan& p,HousePart part,int side,int layer,C c){
    if(part==HousePart::Roof)side=roofSide(p);
    auto wire=[&](V3 a,V3 b){g.rod(a,b,.014f,.014f,4,c,Bloom);};
    auto sprig=[&](V3 a,V3 b,V3 normal){
        V3 width=unit(cross(b-a,normal))*.118f;
        wire(a,b);
        for(float t:{.23f,.52f})for(float s:{-1.f,1.f})
            wire(blend(a,b,t),blend(a,b,t+.236f)+width*s);
    };
    auto q=[&](float x,float y,float z=r+.182f){return site(p,x,z,side,y);};
    V3 out=up(p.front(side),0);
    for(float s:{-1.f,1.f}){
        if(part==HousePart::Door){
            sprig(q(s*.54f,1.35f),q(s*1.114f,.65f),out);
        }else if(part==HousePart::Window){
            if(!layer)sprig(q(s*.27f,.94f),q(s*.53f,.22f),out);
            else sprig(q(s*.776f,.94f),q(s*.926f,1.695f),out);
        }else if(part==HousePart::Wall){
            float x=layer==0?0:layer==1?-.767f:.767f;
            sprig(q(x,1.063f+s*.117f),q(x+s*.17f,1.063f+s*.815f),out);
        }else{
            float row=roofRow(layer);
            float high=pitched(p,side)?ridge+.043f:2.53f;
            sprig(q(s*.147f,high,row),q(s*.96f,high-.299f,row),Y);
        }
    }
}

inline void outline(Mesh& g,const HousePlan& p,HousePart part,int side,C c) {
    auto wire=[&](V3 a,V3 b){g.rod(a,b,.015f,.015f,4,c,Bloom);};
    auto q=[&](float x,float y,float z){return site(p,x,z,side,y);};
    if(part==HousePart::Deck){
        for(float sign:{-1.f,1.f}){
            wire(q(-r,.11f,sign*r),q(r,.11f,sign*r));
            wire(q(sign*r,.11f,-r),q(sign*r,.11f,r));
            wire(q(sign*.26f,.11f,r-.28f),q(0,.11f,r-.055f));
        }
    }else if(part==HousePart::Roof){
        side=roofSide(p);
        if(pitched(p,side)){
            wire(q(0,ridge,-r),q(0,ridge,r));
            for(float sign:{-1.f,1.f}){
                wire(q(sign*r,eave,-r),q(sign*r,eave,r));
                wire(q(sign*r,eave,-r),q(0,ridge,-r));
                wire(q(sign*1.57f,.16f,r+.08f),q(0,ridge,r+.08f));
            }
        }else for(float sign:{-1.f,1.f}){
            wire(q(-r,2.35f,r*sign),q(r,2.35f,r*sign));
            wire(q(sign*r,2.29f,-r),q(sign*r,2.43f,r));
            wire(q(sign*.29f,2.36f,-r),q(sign*.29f,2.5f,r));
        }
    }else{
        float offset=part==HousePart::Door?doorway:postOffset;
        for(float sign:{-1.f,1.f})wire(q(offset*sign,0,r),q(offset*sign,eave,r));
        auto bar=[&](float y){wire(q(-offset,y,r),q(offset,y,r));};
        if(part==HousePart::Window)bar(.925f);
        if(part==HousePart::Wall){bar(.756f);bar(1.445f);}
        if(part==HousePart::Door){bar(.63f);bar(1.025f);bar(1.42f);bar(eave);}
    }
}

} // namespace sw::houseArt
