#pragma once
#include "Assembly.hpp"
#include "Contact.hpp"

namespace sw {

// The stone edge is sampled from the triangles belonging to the two or
// three chips bound to the shaft. Nothing in this file targets a tree.
enum class Motion : uint8_t { Standard, Swing, Thrust, Scrape, Scoop, Draw };
// Contact in the plane perpendicular to the active face. Measure the outer
// skin, not the bounding box of the head (or the name of the assembly).
struct ContactProfile {
    float span=0,depth=0,area=0,edge=0,point=0;
    static ContactProfile measure(const Mesh& m,V3 axis,V3 tangent,float wear){
        float top=-INFINITY;
        for(auto& v:m.v)top=std::max(top,simd_dot(shaping::xyz(v),axis));
        V3 side=cross(axis,tangent);
        V2 lo{INFINITY,INFINITY},hi=-lo;
        auto project=[&](V3 p){
            V2 s{simd_dot(p,tangent),simd_dot(p,side)};
            lo=simd_min(lo,s);hi=simd_max(hi,s);
        };
        float plane=top-.0025f;
        for(size_t k=0;k+2<m.v.size();k+=3)for(int i=0;i<3;++i){
            V3 a=shaping::xyz(m.v[k+i]),b=shaping::xyz(m.v[k+(i+1)%3]);
            float u=simd_dot(a,axis)-plane,v=simd_dot(b,axis)-plane;
            if(u>=0)project(a);
            if((u>=0)!=(v>=0))project(blend(a,b,u/(u-v)));
        }
        V2 dims=simd_max(hi-lo,V2{.0015f,.0015f});
        float span=std::max(dims.x,dims.y),depth=std::min(dims.x,dims.y)+.003f*wear;
        float edge=saturate((span/depth-1.2f)/4.f)*saturate(1-depth/.023f);
        return {span,depth,std::clamp(.32f*span*depth,.000017f,.005f),edge,
                saturate(1-span/.03f)*saturate(1-depth/.023f)};
    }
};
struct StoneEdge {
    ContactProfile profile;
    int quarter=0;
    void orient(shaping::Frame& f)const{
        for(int k=0;k<quarter;++k){auto x=f.x;f.x=-f.z;f.z=x;}
    }
    Motion mode=Motion::Standard;
    bool hard=true;
    void grasp(const Artifact& a,Motion how,V3 hand,int side=0){
        *this={};tool=a.id;mode=how;loss=a.edgeLoss();
        auto box=shaping::bounds(a.shape);
        grip=hand;
        bool end=mode==Motion::Thrust||a.item==Item::Stick||a.item==Item::Log;
        quarter=end?0:side%4;
        V3 axis=end?Y:std::array{X,Z,-X,-Z}[quarter];
        profile=ContactProfile::measure(a.shape,axis,end?X:Y,a.wear);
        auto top=simd_dot(box.mid(),axis)+.5f*simd_dot(box.size(),simd_abs(axis));
        float band=std::min(.014f,simd_dot(box.size(),simd_abs(axis))*.17f);
        shaping::Extents patch;
        int stone=0;
        for(size_t i=0;i<a.shape.v.size();i++){
            auto& v=a.shape.v[i];
            V3 p=shaping::xyz(v);
            if(simd_dot(p,axis)<top-band)continue;
            patch.add(p);
            stone+=(v.attrs&255)==Stone||(v.attrs&255)==Steel;
            if(samples.size()<768){
                samples.push_back(p);
                // A custom grip keeps the vertex address in the assembled skin.
                flakes.push_back(((v.attrs&255)==Stone||(v.attrs&255)==Steel)?int(i):-1);
            }
        }
        if(samples.empty())return;
        center=patch.mid();hard=stone>0;
        width=std::max(.004f,end?patch.size().x:patch.size().y);
        thickness=profile.depth;
        auto m=work::measure(a);
        float lever=std::max(.04f,simd_distance(grip,center));
        float inertia=m.inertia+a.milligrams()*1.e-6f*(simd_distance_squared(m.center,hand)-simd_distance_squared(m.center,a.grip));
        kg=.22f+std::clamp(inertia/sq(lever),0.f,a.milligrams()*1.e-6f);
        if(mode==Motion::Scrape)kg*=.19f;
        flat=(hard?.0007f:.005f)+a.wear*.005f;
        cutting=(hard?.14f+.86f*std::max(profile.edge,profile.point*.5f):.09f)/(1+flat*120);
    }
    uint64_t tool=0;
    std::vector<V3> samples;
    std::vector<int> flakes;
    V3 center{},grip{};
    int loss=0;
    float kg=0,width=0,thickness=0,recession=0,flat=0,cutting=1;
    void mount(const Artifact& a){
        *this={};
        tool=a.id;loss=a.edgeLoss();
        auto chips=workshop::of(a.parts,Item::Stone);
        if(chips.empty())return;
        shaping::Extents head,original;
        float stone=0;
        std::vector<shaping::Frame> mounts;
        for(int i=0;i<int(chips.size());i++){
            const auto& chip=*chips[i];
            stone+=chip.milligrams()*1.e-6f;
            auto m=workshop::stoneMount(a.item,a.length,i,int(chips.size()),chip);
            mounts.push_back(m);
            for(auto& v:chip.shape.v)head.add(m.point(shaping::xyz(v)));
            for(auto& v:chip.original().v)original.add(m.point(shaping::xyz(v)));
        }
        float blade=head.hi.x-std::min(.026f,head.size().x*.30f);
        float pristine=original.hi.x-std::min(.026f,original.size().x*.30f);
        shaping::Extents b;
        auto sample=[&](int i,V3 p,bool fresh){
            if(fresh){if(p.x>=pristine)b.add(p);return;}
            if(p.x<blade)return;
            for(V3 q:samples)if(simd_length_squared(p-q)<sq(.004f))return;
            samples.push_back(p);
            flakes.push_back(i);
        };
        auto skin=[&](int i,const Mesh& mesh,bool fresh){
            auto m=mounts[i];
            for(size_t k=0;k+2<mesh.v.size();k+=3){
                V3 v[3];
                for(int j=0;j<3;j++)v[j]=m.point(shaping::xyz(mesh.v[k+j]));
                if(simd_length_squared(cross(v[1]-v[0],v[2]-v[0]))<1.e-22f)continue;
                for(int e=0;e<3;e++){
                    V3 p=v[e],q=v[(e+1)%3];
                    if(std::max(p.x,q.x)<(fresh?pristine:blade))continue;
                    int steps=std::clamp(int(ceilf(simd_distance(p,q)/.007f)),1,32);
                    for(int j=0;j<=steps;j++)sample(i,blend(p,q,j/float(steps)),fresh);
                }
            }
        };
        for(int i=0;i<int(chips.size());i++){
            skin(i,chips[i]->original(),true);
            skin(i,chips[i]->shape,false);
        }
        if(samples.empty())return;
        // Anchor the grip to the ORIGINAL lashings. A missing tip now
        // shortens the reach. It cannot move the entire axe in the hand.
        center=b.mid();center.x=original.hi.x;
        grip=Y*(center.y-std::clamp(.68f*a.length,.11f,1.03f));
        shaping::Extents actual;
        for(V3 p:samples)actual.add(p);
        width=actual.size().y;thickness=actual.size().z;
        kg=stone+std::max(0.f,a.milligrams()*1.e-6f-stone)/3.f+.39f;
        recession=std::max(0.f,original.hi.x-head.hi.x);
        // Removed volume along the edge increases bearing width. Blunt
        // contact spends more work compressing fibres and less cutting.
        float volume=0;
        for(auto& c:chips)if(c->mineralState){
            volume+=float(shaping::volumeEstimate(c->mineralState->original))*c->edgeLoss()/c->mineralState->initialMg;
        }
        flat=sqrtf(volume/std::max(.012f,b.size().y))+.23f*recession;
        cutting=1.f/(1.f+flat*240.f);
    }
};

struct StrikePose {
    shaping::Frame frame{};
    V3 hand{},edge{};
};
inline StrikePose strokePose(Eye eye,const StoneEdge& blade,float phase,float time,float pull=0){
    V3 f=eye.forward(),r=eye.right(),u=eye.top();
    if(blade.mode!=Motion::Standard&&blade.mode!=Motion::Swing){
        float reach=smooth(.24f,.55f,phase)*(1-smooth(.55f,1.f,phase));
        bool thrust=blade.mode==Motion::Thrust;
        float angle=blend(-.91f,.15f,reach);
        V3 axis=thrust?f:unit(u*cosf(angle+1.28f)+f*sinf(angle+1.28f));
        if(blade.mode==Motion::Scrape)axis=unit(f+u*(.26f-.55f*reach));
        auto pose=shaping::along({},axis,thrust?r:unit(f-r*.15f));
        V3 hand=eye.p+f*(.32f+reach*(thrust?.47f:.32f))+r*(.24f-.22f*reach)-u*(.19f-.16f*reach);
        if(!thrust)hand+=r*(.28f*(1-reach));
        blade.orient(pose);
        pose.origin=hand-pose.direction(blade.grip);
        return {pose,hand,pose.point(blade.center)};
    }
    float handle=blade.center.y-blade.grip.y;
    V3 idleHand=eye.p+f*.445f+r*.303f-u*(.269f-.007f*sinf(time*2.1f));
    V3 idleY=unit(u*.86f+f*.48f-r*.147f);
    V3 idleX=shaping::along({},idleY,f*.66f-r*.98f).x;
    V3 idleEdge=idleHand+idleY*handle+idleX*blade.center.x+cross(idleX,idleY)*blade.center.z;
    // The handle swings across the chest. During the cutting arc the
    // knuckles lead, then the edge takes over and follows through.
    float ready=smooth(.0f,.28f,phase)*(1.f-smooth(.67f,1.f,phase));
    float travel=smooth(.31f,.545f,phase);
    float angle=blend(-.53f,.42f,travel);
    float length=.62f+std::min(.47f,handle*.81f)+std::min(.14f,blade.center.x);
    if(blade.mode==Motion::Swing){
        // Let a crouching player work a low outcrop with a hand stone.
        // Match reach to the working face after a quarter turn.
        auto face=std::array{X,Z,-X,-Z}[blade.quarter];
        length=.62f+std::min(.47f,std::max(0.f,handle)*.81f)+
            std::clamp(simd_dot(blade.center-blade.grip,face),0.f,.14f);
        length+=.24f*(1-smooth(.04f,.35f,handle))*smooth(.56f,.93f,-f.y);
    }
    V3 across=r*(-cosf(angle))+f*sinf(angle);
    V3 strikeX=unit(f*cosf(angle)+r*sinf(angle)-u*.214f);
    V3 strikeY=unit(across+u*.124f-strikeX*simd_dot(strikeX,across+u*.124f));
    // The final part of the arc goes through the line of sight. Moving
    // closer or changing the angle changes where the real edge meets wood.
    float reach=length+.20f*(handle-.4f)+.36f*smooth(.66f,.985f,-f.y);
    float arc=1-smooth(.03f,.44f,travel);
    V3 horizontal=cross(Y,r);
    V3 cleave=unit(blend(horizontal,f,smooth(.42f,.93f,fabsf(eye.pitch))));
    V3 path=eye.p+f*.753f+cleave*(reach*(.235f+.765f*travel)-.753f)
            +r*(.48f*arc+.019f-.026f*travel)+u*(.44f*arc+.016f-.035f*travel);
    V3 edge=blend(blend(idleEdge,eye.p,pull),path,ready);
    V3 y=unit(blend(idleY,strikeY,ready));
    auto pose=shaping::along({},y,unit(blend(idleX,strikeX,ready)));
    blade.orient(pose);
    pose.origin=edge-pose.direction(blade.center);
    return {pose,pose.point(blade.grip),edge};
}

struct WoodImpact {
    V3 point{},motion{},edge{},blade{};
    float span=0,thickness=0,energy=0,momentum=0;
    int tree=-1,body=-1,face=-1;
    float fraction=1;
    bool stone=false;
    Impact surface=Impact::Tree;
    int source=-1,flake=-1;
    uint32_t material=Timber;
    V3 toolPoint{};
    shaping::Frame toolPose{};
    V3 normal{};
    // Each point is on an actual stone face at the time of contact.
    std::vector<V3> contacts;
    bool valid()const{return (tree>=0||body>=0||surface!=Impact::Tree)&&face>=0&&energy>0;}
    WoodImpact local(const shaping::Frame& frame)const{
        auto inverse=[&](V3 p){return V3{simd_dot(p,frame.x),simd_dot(p,frame.y),simd_dot(p,frame.z)};};
        WoodImpact q=*this;
        q.point=inverse(point-frame.origin);q.motion=inverse(motion);
        q.edge=inverse(edge);q.blade=inverse(blade);q.normal=inverse(normal);
        for(auto& p:q.contacts)p=inverse(p-frame.origin);
        return q;
    }
};

// Conservatively bin once per stroke substep. All actual visible solids
// compete for first contact. The tool type never filters the target.
struct StrikeZone {
    struct Candidate {
        ContactIndex::Triangle triangle;
        Impact surface;
        int source;
        uint32_t material;
    };
    std::vector<Candidate> near;
    V3 lo,hi;
    void add(const Mesh& m,const ContactIndex& index,Impact kind){
        for(auto& t:index.sweep(m,lo,hi))
            near.push_back({t,kind,-1,m.v[t.face].attrs&255});
    }
    void add(const Mesh& m,int begin,int end,Impact kind,int id){
        for(int k=begin;k<end;k+=3){
            V3 a=shaping::xyz(m.v[k]),b=shaping::xyz(m.v[k+1]),c=shaping::xyz(m.v[k+2]);
            if(simd_any(simd_min(a,simd_min(b,c))>hi)||simd_any(simd_max(a,simd_max(b,c))<lo))continue;
            near.push_back({{a,b-a,c-a,cross(b-a,c-a),k},kind,id,m.v[k].attrs&255});
        }
    }
};

template<class W>
WoodImpact sweepEdge(const W& w,const StoneEdge& blade,const StrikePose& prev,
                     const StrikePose& next,float dt,bool driven=true){
    WoodImpact strike;
    float at=1.00001f;
    if(blade.samples.empty()||dt<=0)return {};
    shaping::Extents bounds;
    for(auto p:blade.samples){
        bounds.add(prev.frame.point(p));bounds.add(next.frame.point(p));
    }
    StrikeZone zone{{},bounds.lo-.00001f,bounds.hi+.00001f};
    zone.add(w.forest.standing,w.forest.index,Impact::Tree);
    zone.add(w.props,w.rockIndex,Impact::Rock);
    if constexpr(requires{w.housing.solids;}){
        const auto& h=w.housing;
        if constexpr(requires{w.structureIndex();}){
            w.structureIndex().visit(zone.lo,zone.hi,[&](int start,int end){
                zone.add(h.solids,start,end,Impact::House,-1);
            });
        }
        else zone.add(h.solids,0,int(h.solids.v.size()),Impact::House,-1);
    }
    if constexpr(requires{w.survival.mesh;})w.survival.inReach(zone.lo,zone.hi,[&](int id,int first,int end){
        zone.add(w.survival.mesh,first,end,Impact::Source,id);
    });
    if constexpr(requires{w.storage.mesh;})w.storage.inReach(zone.lo,zone.hi,[&](int id,int first,int end){
        zone.add(w.storage.mesh,first,end,Impact::Basket,id);
    });
    bool soil=false;
    if constexpr(requires{w.bed.at(V2{});w.ground(0,0);}){
        auto mid=bounds.mid();
        soil=zone.lo.y<w.ground(mid.x,mid.z)+.34f+simd_length((zone.hi-zone.lo).xz);
    }
    if(zone.near.empty()&&!soil)return {};
    for(int i=0;i<int(blade.samples.size());i++){
        V3 p=blade.samples[i],a=prev.frame.point(p),b=next.frame.point(p),ray=b-a;
        if(driven&&blade.mode==Motion::Standard&&simd_dot(ray,prev.frame.x)<=0)continue;
        float limit=at;
        const StrikeZone::Candidate* touched=nullptr;
        for(const auto& c:zone.near)if(c.triangle.trace(a,ray,limit))touched=&c;
        bool earth=false;
        if constexpr(requires{w.bed.at(V2{});w.ground(0,0);}){
            if(soil){
                auto under=[&](float t){V3 q=a+ray*t;return q.y<=w.ground(q.x,q.z);};
                int steps=std::max(1,int(ceilf(simd_length(ray.xz)*48.f)));
                float begin=0;
                for(int j=1;j<=steps;j++){
                    float end=std::min(limit,float(j)/steps);
                    if(under(end)){
                        if(!under(begin)){
                            for(int k=0;k<11;k++){
                                float t=(begin+end)*.5f;
                                if(under(t))end=t;else begin=t;
                            }
                            limit=end;earth=true;
                        }
                        break;
                    }
                    if(end>=limit)break;
                    begin=end;
                }
            }
        }
        if((!earth&&!touched)||limit>1.f||limit>=at)continue;
        at=limit;strike.point=a+ray*at;strike.motion=ray/dt;
        strike.toolPoint=p;strike.flake=blade.flakes[i];
        if(earth){
            if constexpr(requires{w.bed.at(V2{});w.ground(0,0);}){
                auto q=strike.point;
                float h=.01f;
                strike.surface=Impact::Soil;strike.source=-1;strike.face=w.bed.at(q.xz);strike.material=Earth;
                strike.normal=unit(V3{w.ground(q.x-h,q.z)-w.ground(q.x+h,q.z),2*h,
                    w.ground(q.x,q.z-h)-w.ground(q.x,q.z+h)});
            }
        }else{
            strike.surface=touched->surface;strike.material=touched->material;
            strike.face=touched->triangle.face;strike.source=touched->source;
            strike.normal=unit(touched->triangle.normal);
        }
    }
    if(strike.face<0)return {};
    V3 block;
    auto end=driven?strike.point+unit(prev.hand-strike.point)*.003f:strike.point;
    if(driven&&((strike.surface!=Impact::House&&w.housing.trace(prev.hand,end,block))||
       (strike.surface!=Impact::Rock&&w.rockIndex.trace(w.props,prev.hand,end,block))||
       (strike.surface!=Impact::Basket&&w.storage.trace(prev.hand,end,block))))return {};
    if(strike.surface==Impact::Tree){
        for(auto& range:w.forest.spans)if(strike.face>=range.first&&strike.face<range.end){
            strike.body=range.body;strike.tree=range.tree;
            strike.face-=range.first;
            break;
        }
    }
    if(simd_dot(strike.normal,strike.motion)>0)strike.normal=-strike.normal;
    strike.fraction=at;
    strike.blade=unit(blend(prev.frame.x,next.frame.x,at));
    strike.edge=unit(blend(prev.frame.y,next.frame.y,at));
    strike.toolPose=shaping::along({},strike.edge,strike.blade);
    strike.toolPose.origin=strike.point-strike.toolPose.direction(strike.toolPoint);
    strike.span=blade.width;strike.thickness=blade.thickness;
    float speed=std::min(simd_length(strike.motion),driven?14.f:150.f);
    if(speed<(driven?.21f:.0001f))return {};
    strike.motion=unit(strike.motion)*speed;
    float alignment=driven&&blade.mode==Motion::Standard?saturate(simd_dot(strike.blade,unit(strike.motion))):1.f;
    strike.momentum=blade.kg*speed;
    strike.energy=.5f*blade.kg*sq(speed)*alignment;
    if(!driven)strike.contacts={strike.point};
    else for(auto p:blade.samples)strike.contacts.push_back(blend(prev.frame.point(p),next.frame.point(p),at));
    return strike;
}
}
