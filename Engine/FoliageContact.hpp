#pragma once
#include "TimberDynamics.hpp"
#include "PlantSweep.hpp"
#include "LeafGeometry.hpp"

namespace sw {

// A point is a shared material vertex within one shoot. Anchors, edge
// lengths, mass fractions and triangle indices derive from the specimen.
// Only the elastic displacement and its rate belong in a save file.
class FoliageContact {
    using Frame=shaping::Frame;
public:
    struct Point {V3 shift{},velocity{};};
    std::vector<Point> points;
    int torn=-1;
    float overload=0,jointLift=0;
    V3 tearPoint{},tearImpulse{};

private:
    struct Node {
        V3 rest;
        float length,frequency,flex,mass=0;
        int firstEdge=-1;
    };
    struct Edge {int a,b;float length;int next;};
    struct Face {int a,b,c;V3 normal;float area;};
    struct Spray {
        uint32_t uid;
        int limb;
        int first,end,edge,lastEdge,face,lastFace;
        float radius=0,area=0,neck=0;
    };
    struct Work {
        V3 velocity{},force{},before{},at{};
    };
    uint64_t source=0;
    std::vector<Node> nodes;
    std::vector<Edge> edges;
    std::vector<Face> faces;
    std::vector<Spray> sprays;
    std::vector<Work> work;

    static V3 local(const Frame& frame,V3 p){
        return {simd_dot(frame.x,p),simd_dot(frame.y,p),simd_dot(frame.z,p)};
    }
    V3 bent(int i)const {return nodes[i].rest+points[i].shift;}

    // Preserve each original triangle and its shading, including folded
    // cards with a hand-authored normal. Apply only the bend to that normal.
    void apply(Mesh& out,const Mesh& m,const TreeLimb& l,bool rendering,
               const Spray& s,const Frame& frame)const {
        size_t cursor=0;
        for(int k=s.face;k<s.lastFace;k++,cursor+=3){
            auto& f=faces[k];
            V3 n=face(bent(f.a),bent(f.b),bent(f.c));
            V3 twist=cross(f.normal,n);
            float denom=1.f+simd_dot(f.normal,n);
            size_t j=cursor;
            uint32_t previous=~0u,packed=0;
            for(int i:{f.a,f.b,f.c}){
                const Vertex& v=m.v[l.first+j];
                if(v.normal!=previous){
                    V3 normal=shaping::normal(v);
                    if(denom>.0001f)
                        normal+=cross(twist,normal)+cross(twist,cross(twist,normal))/denom;
                    else normal=-normal;
                    packed=Vertex({},frame.direction(unit(normal)),0,0).normal;
                    previous=v.normal;
                }
                Vertex copy=v;
                V3 position=frame.point(bent(i));
                copy.x=position.x;copy.y=position.y;copy.z=position.z;
                copy.normal=packed;
                // Wind is already resolved in material space.
                if(rendering)copy.attrs&=~0xff00u;
                out.v.push_back(copy);
                ++j;
            }
        }
    }
    void connect(int a,int b){
        if(a==b)return;
        if(a>b)std::swap(a,b);
        int& start=nodes[a].firstEdge;
        for(int i=start;i>=0;i=edges[i].next)if(edges[i].b==b)return;
        edges.push_back({a,b,simd_distance(nodes[a].rest,nodes[b].rest),start});
        start=int(edges.size())-1;
    }
    // Successive projections allow folding at edges. A reinforced central
    // vein resists stretch, but the blade can buckle under compression.
    void constrain(const Spray& s,V3 root) {
        for(int k=s.edge;k<s.lastEdge;k++){
            auto& e=edges[k];
            V3 d=bent(e.b)-bent(e.a);
            float len=simd_length(d);
            if(len<.000001f)continue;
            float change=(len-e.length)/len;
            float a=nodes[e.a].length,b=nodes[e.b].length;
            V3 push=d*(change*(change>0?.87f:.63f)/std::max(.000001f,a+b));
            points[e.a].shift+=push*a;
            points[e.b].shift-=push*b;
        }
        for(int i=s.first;i<s.end;i++){
            float reach=nodes[i].length;
            if(!reach){points[i]={};continue;}
            V3 d=bent(i)-root;
            float len=simd_length(d);
            if(len>reach*1.016f)points[i].shift-=d*((len-reach*1.016f)/len);
            else if(len<reach*.8f&&len>.000001f)
                points[i].shift+=d*((reach*.8f-len)*.62f/len);
        }
    }
public:
    // Rebinding after a broken branch retains deflection of surviving
    // sprays by tree and shoot identity. Their offsets in the mesh can move.
    bool fit(const Mesh& m){
        FoliageContact next;
        next.source=m.treeId;
        size_t oldIndex=0;
        for(int k=0;k<int(m.limbs.size());k++){
            const auto& l=m.limbs[k];
            if(l.role!=TreeRole::Foliage)continue;
            if(l.parent<0||l.parent>=k||!l.count||l.count%3||size_t(l.first)+l.count>m.v.size())return false;
            // Some handled poles also record the fracture caps on a fork
            // as a dependent range. They are wood, not flexible tissue.
            if((m.v[l.first].attrs&255)!=Leaf)continue;
            Spray s{l.uid,k,int(next.nodes.size()),0,int(next.edges.size()),0,int(next.faces.size()),0};
            auto node=[&](uint32_t j){
                const auto& v=m.v[j];
                V3 p=shaping::xyz(v);
                for(int i=s.first;i<int(next.nodes.size());i++)
                    if(simd_all(next.nodes[i].rest==p))return i;
                int i=int(next.nodes.size());
                float d=simd_distance(l.a,p);
                s.radius=std::max(s.radius,d);
                float flex=float((v.attrs>>8)&255)/255.f;
                next.nodes.push_back({p,d,31.f+17.f*(1-flex)+1.9f/(.074f+d),flex});
                return i;
            };
            for(uint32_t j=l.first;j<l.first+l.count;j+=3){
                int a=node(j),b=node(j+1),c=node(j+2);
                V3 ab=next.nodes[b].rest-next.nodes[a].rest,ac=next.nodes[c].rest-next.nodes[a].rest;
                V3 normal=cross(ab,ac);
                float area=.5f*simd_length(normal);
                next.faces.push_back({a,b,c,unit(normal),area});
                for(int i:{a,b,c})next.nodes[i].mass+=area/3;
                s.area+=area;
                next.connect(a,b);
                next.connect(b,c);
                next.connect(c,a);
            }
            s.end=int(next.nodes.size());s.lastFace=int(next.faces.size());s.lastEdge=int(next.edges.size());
            const auto& parent=m.limbs[l.parent];
            float neck=blend(parent.r0,parent.r1,l.attach);
            // A terminal spray bears through the narrower of its woody
            // attachment and the bundle of fibres supplying its own area.
            s.neck=std::max(.0015f,std::min(.645f*neck,.0067f*sqrtf(s.area)));
            float density=l.kilograms()/std::max(1.e-12f,s.area);
            for(int i=s.first;i<s.end;i++)next.nodes[i].mass*=density;
            next.points.resize(s.end);
            while(oldIndex<sprays.size()&&sprays[oldIndex].uid<s.uid)++oldIndex;
            if(m.treeId==source&&oldIndex<sprays.size()){
                auto& old=sprays[oldIndex];
                if(old.uid==s.uid&&old.end-old.first==s.end-s.first&&old.end<=int(points.size()))
                    std::copy(points.begin()+old.first,points.begin()+old.end,next.points.begin()+s.first);
            }
            next.sprays.push_back(s);
        }
        next.work.resize(next.points.size());
        *this=std::move(next);
        return true;
    }

    // Standing tips use the same wind function as the Metal vertex pass.
    // On contact the solver takes over in exactly that pose.
    static V3 sway(V3 p,float flex,float t){
        float w=sinf(p.x*.84f+p.z*.37f+t*1.51f)+.48f*sinf(p.z*1.6f+t*2.39f+p.y);
        return V3{.037f,0,.019f}*(flex*w);
    }
    void open(const Mesh& m,const Frame& pose,const BranchStrain& branches,float clock){
        if(!points.empty()||!fit(m))return;
        for(auto& s:sprays){
            auto f=branches.frame(pose,s.limb);
            for(int i=s.first;i<s.end;i++){
                auto& node=nodes[i];
                if(!node.length)continue;
                auto q=f.point(node.rest);
                points[i].shift=local(f,sway(q,node.flex,clock));
                points[i].velocity=local(f,(sway(q,node.flex,clock+.001f)-sway(q,node.flex,clock))/.001f);
            }
        }
    }
    struct Touch {
        int limb;
        Frame pose;
        PlantSweep::Hit hit;
        V3 flight{},spin{};
        bool tear=false;
        int bond=-1;
    };
    // A collision can affect several separate leaves. Take all measurements
    // before changing any range, and cut each original junction at most once.
    std::vector<Touch> probe(const Mesh& m,const Frame& pose,const BranchStrain& branches,
                             const PlantSweep& sweep,float clock)const{
        std::vector<Touch> result;
        if(sprays.empty()){
            for(int j=0;j<int(m.limbs.size());j++){
                auto& l=m.limbs[j];
                if(l.role!=TreeRole::Foliage||(m.v[l.first].attrs&255)!=Leaf)continue;
                Frame f=branches.frame(pose,j);
                auto point=[&](int k){
                    auto& v=m.v[k];
                    V3 p=f.point(shaping::xyz(v));
                    return p+sway(p,((v.attrs>>8)&255)/255.f,clock);
                };
                PlantSweep::Hit hit;
                for(uint32_t k=l.first;k<l.first+l.count;k+=3)
                    sweep.triangle(point(k),point(k+1),point(k+2),hit);
                if(hit.valid())result.push_back({j,f,hit});
            }
        }else for(auto& s:sprays){
            Frame f=branches.frame(pose,s.limb);
            V3 root=f.point(m.limbs[s.limb].a);
            float span=s.radius*1.21f+.063f;
            if(!sweep.near(root-span,root+span))continue;
            PlantSweep::Hit hit;
            for(int j=s.face;j<s.lastFace;j++){
                auto& tri=faces[j];
                sweep.triangle(f.point(bent(tri.a)),f.point(bent(tri.b)),f.point(bent(tri.c)),hit);
            }
            if(hit.valid())result.push_back({s.limb,f,hit});
        }
        return result;
    }
    void respond(const Mesh& m,PlantSweep& sweep,Touch& contact){
        auto& l=m.limbs[contact.limb];
        auto at=std::lower_bound(sprays.begin(),sprays.end(),contact.limb,
                                  [](const Spray& s,int k){return s.limb<k;});
        if(at==sprays.end()||at->limb!=contact.limb||!l.milligrams())return;
        auto& s=*at;
        auto& hit=contact.hit;
        auto& f=contact.pose;
        V3 q=local(f,hit.point-f.origin);
        V3 speed=local(f,hit.velocity);
        V3 push=local(f,hit.push);
        float kg=l.kilograms();
        float v=simd_length(speed);
        float lever=simd_distance(q,l.a);
        float distance=std::max(.013f,.22f*s.radius+sweep.radius);
        float demand=0;
        V3 momentum{},moment{};
        for(int i=s.first;i<s.end;i++){
            auto& n=nodes[i];
            if(!n.length)continue;
            float w=1.f/(1.f+simd_distance_squared(q,bent(i))/sq(distance));
            float factor=w*std::min(1.f,n.length/std::max(.005f,lever));
            V3 change=(speed-points[i].velocity)*factor;
            V3 impulse=change*n.mass;
            momentum+=impulse;
            moment+=cross(bent(i)-l.a,impulse);
            V3 delta=push*factor;
            if(simd_length_squared(delta)>sq(.69f*n.length))delta=unit(delta)*(.69f*n.length);
            points[i].shift+=delta;
            points[i].velocity+=change;
        }
        // An edge of zero radius transfers momentum without displacing
        // the sheet at the instant of fracture. Preserve its swept pose.
        if(hit.pressure>0)constrain(s,l.a);
        float duration=sweep.sharp?.003f:.029f+.18f*s.radius/std::max(.5f,v);
        float area=pi*sq(s.neck);
        float shear=simd_length(momentum)/(duration*area);
        float bending=simd_length(moment)/(duration*.25f*area*s.neck);
        demand=hypotf(bending/27.e6f,shear/3.6e6f);
        // An edge concentrates work at the loaded vein. A broad shoulder
        // bends the plate and loads the stalk over a much longer interval.
        float available=std::max(0.f,sweep.energy-sweep.spent);
        botany::Veins veins(l);
        contact.bond=sweep.sharp?veins.locate(m,l,q,[&](uint32_t j){
            auto& tri=faces[s.face+j/3];
            return points[j%3==0?tri.a:j%3==1?tri.b:tri.c].shift;
        }):0;
        float sever=area*(sweep.sharp?380.f:1020.f)*veins.strength(contact.bond);
        float work=std::min(.5f*kg*v*v,available);
        float launch=std::min(.28f*v,4.8f);
        contact.tear=(demand>1||(sweep.sharp&&v>1.8f))&&work>sever;
        if(contact.tear){
            launch=std::min(launch,sqrtf((work-sever)/kg));
            contact.flight=unit(hit.velocity)*launch;
            V3 arm=hit.point-f.point(l.a);
            contact.spin=cross(arm,contact.flight)/std::max(.0001f,sq(s.radius));
            sweep.spent+=sever+sq(launch)*kg;
            ++sweep.torn;
        }else{
            sweep.spent+=std::min(work,.5f*simd_length_squared(momentum)/kg);
            ++sweep.bent;
        }
    }
    template<class Visit>
    void triangles(const Mesh& m,const Frame& pose,const BranchStrain& branches,Visit&& visit)const{
        size_t cursor=0;
        for(int i=0;i<int(m.limbs.size());i++){
            auto& l=m.limbs[i];
            if(l.role!=TreeRole::Foliage||(m.v[l.first].attrs&255)!=Leaf)continue;
            Frame f=branches.frame(pose,i);
            while(cursor<sprays.size()&&sprays[cursor].limb<i)++cursor;
            if(cursor<sprays.size()&&sprays[cursor].limb==i&&sprays[cursor].uid==l.uid){
                auto& s=sprays[cursor];
                if constexpr(requires{visit.test(i,f.point(l.a),s.radius);})
                    if(!visit.test(i,f.point(l.a),s.radius*1.1f))continue;
                for(int k=s.face;k<s.lastFace;k++){
                    auto& a=faces[k];
                    visit(i,f.point(bent(a.a)),f.point(bent(a.b)),f.point(bent(a.c)));
                }
            }else for(uint32_t k=l.first;k<l.first+l.count;k+=3){
                auto* v=&m.v[k];
                visit(i,f.point(shaping::xyz(v[0])),f.point(shaping::xyz(v[1])),f.point(shaping::xyz(v[2])));
            }
        }
    }
    void submit(Mesh& g,const Mesh& m,const Frame& pose,const BranchStrain* branches=nullptr)const{
        if(m.limbs.empty()||(sprays.empty()&&(!branches||branches->bends.empty()))){
            shaping::rigid(g,m,pose);return;
        }
        size_t cursor=0;
        for(int i=0;i<int(m.limbs.size());i++){
            const auto& l=m.limbs[i];
            Frame fibre=branches?branches->frame(pose,i):pose;
            while(cursor<sprays.size()&&sprays[cursor].limb<i)++cursor;
            if(cursor<sprays.size()&&sprays[cursor].limb==i){
                auto& s=sprays[cursor];
                if(s.uid==l.uid&&s.end<=int(points.size())&&3*(s.lastFace-s.face)==int(l.count)){
                    apply(g,m,l,true,s,fibre);
                    continue;
                }
            }
            shaping::rigid(g,m.v.data()+l.first,l.count,fibre);
        }
    }
    // A clipped edge creates new material points. Interpolate their
    // motion on the old triangles, then bind those values to the new mesh.
    struct Seam {uint32_t uid=0;std::vector<Point> values;};
    Seam capture(uint32_t uid)const{
        Seam state{uid};
        for(auto& s:sprays)if(s.uid==uid){
            state.values.reserve(3*(s.lastFace-s.face));
            for(int j=s.face;j<s.lastFace;j++){
                auto& f=faces[j];
                for(int i:{f.a,f.b,f.c})state.values.push_back(points[i]);
            }
            break;
        }
        return state;
    }
    void restore(const Seam& state){
        for(auto& s:sprays)if(s.uid==state.uid){
            if(int(state.values.size())!=3*(s.lastFace-s.face))return;
            int at=0;
            for(int j=s.face;j<s.lastFace;j++){
                auto& f=faces[j];
                for(int i:{f.a,f.b,f.c})points[i]=state.values[at++];
            }
            return;
        }
    }
    Mesh portion(const Mesh& m,int limb)const {
        Mesh part;
        if(limb<0||limb>=int(m.limbs.size()))return part;
        const auto& l=m.limbs[limb];
        if(l.role!=TreeRole::Foliage||size_t(l.first)+l.count>m.v.size())return part;
        for(const auto& s:sprays)if(s.uid==l.uid&&s.end<=int(points.size())&&
                3*(s.lastFace-s.face)==int(l.count)){
            part.v.reserve(l.count);
            apply(part,m,l,false,s,{});
            return part;
        }
        part.v.assign(m.v.begin()+l.first,m.v.begin()+l.first+l.count);
        return part;
    }
    template<class W>
    void step(const W& world,const Mesh& m,const Frame& pose,TimberDynamics& motion,
              float dt,bool settled=false,float breeze=-1);
};

template<class W>
void FoliageContact::step(const W& world,const Mesh& m,const Frame& body,
                          TimberDynamics& motion,float dt,bool settled,float breeze) {
    torn=-1;overload=jointLift=0;tearPoint=tearImpulse={};
    if(sprays.empty()||!(dt>0)||!std::isfinite(dt)||nodes.size()!=points.size())return;
    dt=std::min(dt,.05f);
    for(const auto& s:sprays){
        if(s.limb>=int(m.limbs.size()))continue;
        const auto& l=m.limbs[s.limb];
        if(l.uid!=s.uid)continue;
        Frame pose=motion.branches.frame(body,s.limb);
        V3 up=local(pose,Y);
        V3 root=pose.point(l.a);
        float radius=s.radius*1.08f;
        bool rock=nearStone(world,root,radius);
        float ground=world.ground(root.x,root.z);
        bool touching=rock||root.y-ground<radius*1.85f+.025f;
        // At a junction the woody and leaf solvers share one material
        // point. A small ridge between two bark rings can touch that
        // point directly. Correct the parent body, leaving the bond intact.
        if(breeze<0&&(rock||root.y<ground))
            jointLift=std::max(jointLift,(rock?woodSupport(world,root.x,root.z):ground)-root.y);
        auto close=[&](V3 q) {
            // The same maximum slope envelope as woody contact, applied
            // per vertex. Always recheck the settled pose on exact soil.
            return settled||q.y<=ground+.031f+1.48f*simd_distance(q.xz,root.xz)
                ||(rock&&nearStone(world,q,.003f));
        };
        V3 air{};
        for(int i=s.first;i<s.end;i++){
            auto& w=work[i];
            w.before=points[i].shift;
            w.force={};
            w.at=pose.point(bent(i));
            w.velocity=local(pose,motion.branchVelocity(body,s.limb,w.at))+points[i].velocity;
        }
        // Quadratic pressure integrated over the deformed triangle normals.
        // Overlapping sprays share the available projected area.
        float shielding=.5f*1.225f*.61f*std::min(.65f,1.2f*sq(radius)/std::max(.0001f,s.area));
        for(int k=s.face;k<s.lastFace;k++){
            auto f=faces[k];
            V3 n=unit(cross(bent(f.b)-bent(f.a),bent(f.c)-bent(f.a)));
            V3 flow=(work[f.a].velocity+work[f.b].velocity+work[f.c].velocity)/3;
            float speed=simd_dot(n,flow);
            V3 force=-n*(speed*fabsf(speed)*f.area*shielding);
            for(int i:{f.a,f.b,f.c})work[i].force+=force/3;
            air+=force;
        }
        // Implicit spring-damper integration. Shorter veins meet more
        // resistance and a flexible tip responds to less pressure.
        for(int i=s.first;i<s.end;i++){
            const auto& node=nodes[i];
            auto& p=points[i];
            if(!node.length){p={};continue;}
            float hz=node.frequency;
            V3 acc=work[i].force/std::max(1.e-7f,node.mass);
            float bound=simd_length(work[i].velocity)/dt;
            if(simd_length_squared(acc)>sq(bound))acc=unit(acc)*bound;
            V3 target=breeze<0?V3{}:local(pose,sway(pose.point(node.rest),node.flex,breeze));
            p.velocity=(p.velocity+dt*(acc-(p.shift-target)*sq(hz)))/(1.f+1.23f*hz*dt+sq(hz*dt));
            p.shift+=p.velocity*dt;
        }
        constrain(s,l.a);

        V3 impulse{},moment{},center{};
        float total=0;
        if(touching){
            for(int i=s.first;i<s.end;i++){
                auto& p=points[i];
                if(!nodes[i].length)continue;
                V3 q=pose.point(bent(i));
                if(!close(q))continue;
                V3 normal=Y;
                float lift=woodSupport(world,q.x,q.z,&normal)+.002f-q.y;
                if(lift<=0)continue;
                p.shift+=up*lift;
                // Transfer the encountered part of the spray's momentum
                // through the joint. The material point can slide along
                // the surface but loses normal speed against the facet.
                V3 velocity=pose.direction(work[i].velocity);
                float inward=std::max(0.f,-simd_dot(velocity,normal));
                V3 slip=velocity-normal*simd_dot(velocity,normal);
                float slide=simd_length(slip);
                V3 friction=slip*std::min(.73f,.54f*inward/std::max(.0001f,slide));
                p.shift-=local(pose,friction)*dt;
                V3 impact=(normal*inward-friction)*nodes[i].mass;
                float j=simd_length(impact);
                impulse+=impact;
                moment+=cross(q-root,impact);
                center+=q*j;total+=j;
            }
            if(total>0)constrain(s,l.a);
            // A stone can pass between the corners of a broad leaf. Test
            // the clipped triangle itself against the visible rock faces.
            for(int i=s.first;i<s.end;i++)work[i].at=pose.point(bent(i));
            if constexpr(requires{world.stoneContact.intersect(world,root,root,root,
                                                          std::declval<StoneContact::Overlap&>());}){
                if(rock)for(int k=s.face;k<s.lastFace;k++){
                    auto& f=faces[k];
                    StoneContact::Overlap hit;
                    world.stoneContact.intersect(world,work[f.a].at,work[f.b].at,work[f.c].at,hit);
                    if(hit.normal.y<=0||hit.gap>=0)continue;
                    float lift=.001f-hit.gap/hit.normal.y;
                    for(int i:{f.a,f.b,f.c})if(nodes[i].length){
                        work[i].at.y+=lift;
                        points[i].shift+=up*lift;
                    }
                }
            }
            for(int i=s.first;i<s.end;i++){
                if(!nodes[i].length)continue;
                auto q=work[i].at;
                if(!total||!close(q))continue;
                float lift=woodSupport(world,q.x,q.z)+.002f-q.y;
                if(lift>0)points[i].shift+=up*lift;
            }
        }
        for(int i=s.first;i<s.end;i++){
            auto& p=points[i];
            V3 v=(p.shift-work[i].before)/dt;
            float speed2=simd_length_squared(v);
            p.velocity=settled?V3{}:speed2>sq(27.f)?v*(27.f/sqrtf(speed2)):v;
        }
        if(total>0&&l.milligrams()>0){
            // Peak bending stress M/Z and shear F/A at the actual junction.
            // Flexible tissue arrests the incident momentum over a finite
            // crush distance, avoiding frame-rate-dependent failure peaks.
            float incoming=total/std::max(.0001f,l.kilograms());
            float arrest=dt+.029f*s.radius/std::max(1.f,incoming);
            float area=pi*sq(s.neck);
            float bending=simd_length(moment)/(arrest*.25f*area*s.neck);
            float shear=simd_length(impulse)/(arrest*area);
            float demand=hypotf(bending/27.e6f,shear/3.6e6f);
            if(demand>overload){
                overload=demand;
                tearPoint=center/total;
                tearImpulse=impulse;
                if(demand>1)torn=s.limb;
            }
        }
        // Drag and impact can remove kinetic energy from the moving trunk.
        // Once a support is quiet, static friction takes the remaining load.
        if(breeze<0&&!settled&&motion.quiet==0&&motion.fitted()){
            V3 reaction=pose.direction(air)*dt+impulse;
            if(simd_length_squared(reaction)>1.e-15f)
                motion.resistBranch(body,s.limb,total>0?center/total:root,reaction);
        }
    }
}
}
