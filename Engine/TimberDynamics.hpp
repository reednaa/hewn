#pragma once
#include "Shaping.hpp"
#include "BranchStrain.hpp"
#include "TimberContact.hpp"
#include "StoneContact.hpp"
#include "TreeParts.hpp"
#include "WorkRanges.hpp"

namespace sw {

// Local material point still attached to a world-space band of fibres. The
// band supplies the instantaneous bending axis and the available moment.
struct TimberTether {
    V3 local{},anchor{},axis{1,0,0};
    float stiffness=0,damping=0,limit=INFINITY,angle=0;
    V3 torque{};
};
struct TimberStump {
    V3 base{},top{};
    float radius=0;
    const WoodGrid* wood=nullptr;

    // Measure penetration against the surviving fibre underneath this
    // contact. A long tooth on the falling piece starts in a matching
    // recess, so it must not receive a push from the nominal section.
    float gap(V3 point)const{
        const auto& g=*wood;
        V3 p=g.local(point)/g.pitch;
        auto site=voronoi::address(p);
        int col=g.cell(int(site.x),0,int(site.z));
        if(col<0)return INFINITY;
        int j=std::max(g.state.first,int(floorf(p.y-WoodGrid::relief-.0015f/g.pitch)));
        while(j<g.state.last&&!g.solid(j*g.layer()+col))++j;
        if(j>=g.state.last)return INFINITY;
        while(j<g.state.last&&g.solid(j*g.layer()+col))++j;
        V2 at=p.xz;
        float end=j+g.endOffset({site.x,float(j),site.z},voronoi::Footprint(int(site.z)),&at);
        return (p.y-end)*g.pitch;
    }
};
// The peak surface impact in one step. Local identifies the actual material
// point before any separation correction or a subsequent substep.
struct TimberStrike {
    V3 point{},normal{},local{};
    float joules=0,impulse=0;
    int limb=-1;
};

// Free rotation uses the complete inertia tensor about the measured centre of
// mass. The mesh stays in its original coordinates. Only its frame changes.
class TimberDynamics {
    using Frame=shaping::Frame;
    using D=simd_double3;
    static D wide(V3 v){return {double(v.x),double(v.y),double(v.z)};}
    static V3 narrow(D v){return {float(v.x),float(v.y),float(v.z)};}
    struct Matrix {
        D x{},y{},z{};
        D operator*(D p) const {return x*p.x+y*p.y+z*p.z;}
        V3 operator*(V3 p) const {return narrow(*this*wide(p));}
        D solve(D b) const {
            D u=simd_cross(y,z),v=simd_cross(z,x),w=simd_cross(x,y);
            return D{simd_dot(u,b),simd_dot(v,b),simd_dot(w,b)}/simd_dot(x,u);
        }
    } tensor,inverse;

    // Raw first and second moments, accumulated in double precision. The
    // long axis of a slender branch can have very little rotational inertia.
    struct Moments {
        double mass=0;
        D first{},x{},y{},z{};
        void outer(D p,double scale) {
            x+=p*(p.x*scale);y+=p*(p.y*scale);z+=p*(p.z*scale);
        }
        void add(D p,double kg) {
            mass+=kg;first+=p*kg;outer(p,kg);
        }
        void combine(const Moments& section,double kg) {
            double density=kg/section.mass;
            mass+=kg;first+=section.first*density;
            x+=section.x*density;y+=section.y*density;z+=section.z*density;
        }
        // Signed tetrahedra retain the void left by every excised chip. A
        // triangular leaf uses area weighting with the same simplex formula.
        bool faces(const Mesh& mesh,size_t start,size_t end,V3 base,V3 pole,double kg,bool volume,
                   bool unoriented=false) {
            Moments result;
            D root=wide(pole-base);
            for (size_t k=start;k<end;k+=3) {
                D a=wide(shaping::xyz(mesh.v[k])-base);
                D b=wide(shaping::xyz(mesh.v[k+1])-base);
                D c=wide(shaping::xyz(mesh.v[k+2])-base);
                D sum=a+b+c;
                double amount;
                if (volume) {
                    amount=simd_dot(a-root,simd_cross(b-root,c-root));
                    if (unoriented) amount=fabs(amount);
                    sum+=root;
                } else amount=simd_length(simd_cross(b-a,c-a));
                double scale=amount/(volume?20.:12.);
                result.mass+=amount;
                result.first+=sum*(amount/(volume?4.:3.));
                result.outer(a,scale);result.outer(b,scale);result.outer(c,scale);
                result.outer(sum,scale);
                if (volume) result.outer(root,scale);
            }
            if (fabs(result.mass)<1.e-22) return false;
            combine(result,kg);
            return true;
        }
        bool finish(TimberDynamics& body,V3 base) {
            if (!(mass>0)) return false;
            D com=first/mass;
            outer(com,-mass);
            double trace=x.x+y.y+z.z+mass*1.e-12;
            D a=D{trace,0,0}-x,b=D{0,trace,0}-y,c=D{0,0,trace}-z;
            D p=simd_cross(b,c),q=simd_cross(c,a),r=simd_cross(a,b);
            double det=simd_dot(a,p);
            if (!(det>0)) return false;
            body.tensor={a,b,c};
            body.inverse={p/det,q/det,r/det};
            if (!treeparts::finite(narrow(body.inverse.x))||body.inverse.x.x<=0) return false;
            body.mass=float(mass);
            body.localCenter=base+narrow(com);
            return true;
        }
    };
    struct Sample {
        V3 point;
        float radius,roll;
        size_t first,end;
        int limb;
    };
    std::vector<Sample> support;
    float reach2=0;
    V3 tip{};
    std::vector<V3> corners;
    struct Facet {V3 a,b,c;};
    std::vector<Facet> facets;
    struct Skin: Sample {uint32_t uid;bool scar;};
    std::vector<Skin> skins;
    // Fracture faces can contain thousands of tiny neighbouring triangles.
    // Bound consecutive runs separately to cull entire patches of a notch.
    struct Patch {V3 center;float radius;size_t first,end;};
    std::vector<Patch> patches;
    void skin(const Mesh& shape,const TreeLimb& limb) {
        size_t first=patches.size();
        size_t end=size_t(limb.first)+limb.count;
        for (size_t k=limb.first;k<end;) {
            size_t start=facets.size();
            size_t limit=std::min(end,k+48*3);
            shaping::Extents bounds;
            for (;k<limit;k+=3) {
                auto* p=&shape.v[k];
                V3 a=shaping::xyz(p[0]),b=shaping::xyz(p[1]),c=shaping::xyz(p[2]);
                bounds.add(a);bounds.add(b);bounds.add(c);
                facets.push_back({a,b,c});
            }
            patches.push_back({bounds.mid(),.5f*simd_length(bounds.size()),start,facets.size()});
        }
        float r=std::max(limb.r0,limb.r1);
        skins.push_back({{(limb.a+limb.b)*.5f,.5f*simd_distance(limb.a,limb.b)+r,
                         .5f*(limb.r0+limb.r1),first,patches.size(),int(&limb-shape.limbs.data())},
                         limb.uid,limb.netVolume>0});
    }
    // A new bite refits the entire body. Reuse a sibling's ordered contact
    // samples only when every fracture triangle is still identical. The
    // local limb number may have changed after a fork detached.
    bool reuseSurface(const TimberDynamics& before){
        const auto& now=skins.back();
        size_t start=patches[now.first].first;
        size_t count=facets.size()-start;
        for(const auto& old:before.skins){
            if(!old.scar||old.uid!=now.uid)continue;
            size_t prior=before.patches[old.first].first;
            if(before.patches[old.end-1].end-prior!=count)return false;
            for(size_t i=0;i<count;i++){
                auto& a=facets[start+i];
                auto& b=before.facets[prior+i];
                if(!simd_equal(a.a,b.a)||!simd_equal(a.b,b.b)||!simd_equal(a.c,b.c))return false;
            }
            for(auto& s:before.support)if(s.limb==old.limb){
                size_t first=corners.size();
                corners.insert(corners.end(),before.corners.begin()+s.first,before.corners.begin()+s.end);
                support.push_back({s.point,s.radius,now.roll,first,corners.size(),now.limb});
            }
            return true;
        }
        return false;
    }
    template<class W,class Accept>
    void rockFaces(const W& w,const Frame& body,Accept&& accept) const {
        if constexpr (requires(StoneContact::Overlap& h){w.stoneContact.intersect(w,X,Y,Z,h);}) {
            for (const auto& s:skins) {
                Frame pose=branches.frame(body,s.limb);
                if (!nearStone(w,pose.point(s.point),s.radius+.002f)) continue;
                StoneContact::Overlap hit;
                for (size_t j=s.first;j<s.end;j++) {
                    auto& patch=patches[j];
                    if (s.end-s.first>1&&!nearStone(w,pose.point(patch.center),patch.radius+.002f)) continue;
                    for (size_t k=patch.first;k<patch.end;k++) {
                        const auto& tri=facets[k];
                        w.stoneContact.intersect(w,pose.point(tri.a),pose.point(tri.b),pose.point(tri.c),hit);
                    }
                }
                if (hit.normal.y>0) accept(hit,s);
            }
        }
    }

    // Uncut bark uses its original polygon orientation. Evaluate intermediate
    // cross sections on long edges so a ridge between the ends can support it.
    void rings(const Mesh& shape,const TreeLimb& limb,V3 axis) {
        V3 radial{};
        float score=-1;
        for (size_t k=limb.first;k<size_t(limb.first)+limb.count;k++) {
            V3 p=shaping::xyz(shape.v[k])-limb.a;
            V3 side=p-axis*simd_dot(axis,p);
            if (simd_length_squared(side)>score) {score=simd_length_squared(side);radial=side;}
        }
        radial=unit(radial);
        V3 side=cross(radial,axis),rim[16];
        for (uint32_t i=0;i<limb.sides;i++) {
            float t=tau*i/limb.sides;
            rim[i]=radial*cosf(t)+side*sinf(t);
        }
        float distance=simd_distance(limb.a,limb.b);
        int n=std::clamp(int(ceilf(distance/.18f)),1,128);
        for (int i=0;i<=n;i++) {
            float t=float(i)/n,r=blend(limb.r0,limb.r1,t);
            size_t first=corners.size();
            for (uint32_t j=0;j<(r>0?limb.sides:1);j++) corners.push_back(rim[j]*r);
            support.push_back({blend(limb.a,limb.b,t),r,r,first,corners.size(),int(&limb-shape.limbs.data())});
        }
    }

    // A notched limb no longer has a whole ring. Bin its actual bark and
    // fracture faces spatially, retaining their positions for narrow phase.
    void surface(const Mesh& m,size_t first,size_t end,float roll,int limb=-1) {
        struct Point {V3 p;int i,j,k;};
        std::vector<Point> points;
        points.reserve(end-first);
        // Fracture triangles share most of their vertices. A direct-mapped
        // cache discards only exact repeats before the expensive sort.
        // Collisions simply fall through to the ordered duplicate check.
        bool large=end-first>=384;
        int bits=end-first>32768?15:12;
        std::vector<uint32_t> recent(large?1u<<bits:0);
        auto insert=[&](V3 p){
            if(large){
                auto& slot=recent[shaping::pointHash(p)>>(32-bits)];
                if(slot&&simd_all(points[slot-1].p==p))return;
                slot=uint32_t(points.size()+1);
            }
            points.push_back({p,int(floorf(8*p.x)),int(floorf(8*p.y)),int(floorf(8*p.z))});
        };
        for (size_t k=first;k<end;k+=3) for (int i=0;i<3;i++) {
            V3 a=shaping::xyz(m.v[k+i]),b=shaping::xyz(m.v[k+(i+1)%3]);
            insert(a);
            if(simd_distance_squared(a,b)<sq(.179f))continue;
            int n=std::clamp(int(ceilf(simd_distance(a,b)/.18f)),1,128);
            for (int j=1;j<n;j++) insert(blend(a,b,float(j)/n));
        }
        // A fresh break concentrates thousands of samples in a few
        // neighbouring eighth-metre cells. Count into those exact cells,
        // then sort each occupied cell independently in coordinate order.
        auto less=[](const Point& a,const Point& b){
            if(a.p.x!=b.p.x)return a.p.x<b.p.x;
            if(a.p.y!=b.p.y)return a.p.y<b.p.y;
            return a.p.z<b.p.z;
        };
        auto bucket=[&]{
            if(points.size()<2048)return false;
            auto lo=points[0],hi=lo;
            for(auto& p:points){
                lo.i=std::min(lo.i,p.i);lo.j=std::min(lo.j,p.j);lo.k=std::min(lo.k,p.k);
                hi.i=std::max(hi.i,p.i);hi.j=std::max(hi.j,p.j);hi.k=std::max(hi.k,p.k);
            }
            int64_t ni=int64_t(hi.i)-lo.i+1,nj=int64_t(hi.j)-lo.j+1,nk=int64_t(hi.k)-lo.k+1;
            if(ni>65536||nj>65536||nk>65536||ni*nj*nk>65536)return false;
            auto bin=[&](const Point& p){return ((p.i-lo.i)*int(nj)+p.j-lo.j)*int(nk)+p.k-lo.k;};
            std::vector<size_t> ends(ni*nj*nk);
            for(auto& p:points)++ends[bin(p)];
            size_t total=0;
            std::vector<size_t> offsets{0};
            for(auto& count:ends){
                size_t n=count;
                count=total;total+=n;
                if(n)offsets.push_back(total);
            }
            std::vector<Point> grouped(points.size());
            for(auto& p:points)grouped[ends[bin(p)]++]=p;
            points.swap(grouped);
            int jobs=std::min<int>(offsets.size()-1,12);
            workRanges(jobs,[&](int job){
                for(size_t b=job;b+1<offsets.size();b+=jobs)
                    std::sort(points.begin()+offsets[b],points.begin()+offsets[b+1],less);
            });
            return true;
        };
        if(!bucket())std::sort(points.begin(),points.end(),[&](const Point& a,const Point& b){
            if(a.i!=b.i)return a.i<b.i;
            if(a.j!=b.j)return a.j<b.j;
            if(a.k!=b.k)return a.k<b.k;
            return less(a,b);
        });
        for (size_t i=0;i<points.size();) {
            size_t n=i;
            shaping::Extents bounds;
            auto& p=points[i];
            while (n<points.size()&&points[n].i==p.i&&points[n].j==p.j&&points[n].k==p.k)
                bounds.add(points[n++].p);
            V3 center=bounds.mid();
            size_t start=corners.size();
            for (size_t j=i;j<n;j++)
                if (j==i||simd_distance_squared(points[j].p,points[j-1].p)>1.e-12f)
                    corners.push_back(points[j].p-center);
            support.push_back({center,.5f*simd_length(bounds.size()),roll,start,corners.size(),limb});
            i=n;
        }
    }
    struct Contact {
        V3 arm,normal,tangent{};
        float gap,target,normalImpulse=0,radius;
        float approach;
        int limb;
        bool stone;
        float normalResponse;
        V3 material,bodyPoint;
        int house=-1;
        const TimberNeighbor* neighbor=nullptr;
        V3 otherArm{},otherPoint{};
    };
    std::vector<Contact> contacts;
    void noteImpact(const Contact& c,V3 com,float impulse) {
        if (c.limb<0||impulse<=0||c.approach<=0) return;
        // Normal work for a velocity change from approach to rebound.
        float energy=.5f*impulse*(c.approach-c.target);
        auto& result=c.stone?stoneHit:soilHit;
        TimberStrike hit{com+c.arm-c.normal*c.gap,c.normal,c.material,energy,impulse,c.limb};
        if(c.house>=0){
            if(energy>houseHit.joules){houseHit=hit;houseFace=c.house;}
            return;
        }
        if(c.neighbor){
            if(energy>timberHit.joules)timberHit=hit;
            return;
        }
        if (energy>result.joules) result=hit;
        for(auto& at:strikes)if(at.stone==c.stone&&at.hit.limb==c.limb){
            if(energy>at.hit.joules)at.hit=hit;
            return;
        }
        strikes.push_back({hit,c.stone});
    }
    static V3 local(const Frame& f,V3 v) {
        return {simd_dot(v,f.x),simd_dot(v,f.y),simd_dot(v,f.z)};
    }
    static void turn(Frame& f,V3 change) {
        float angle=simd_length(change);
        if (angle<1.e-9f) return;
        V3 axis=change/angle;
        float c=cosf(angle),s=sinf(angle);
        auto spin=[&](V3 p){return c*p+s*cross(axis,p)+(1-c)*simd_dot(axis,p)*axis;};
        f.x=unit(spin(f.x));
        f.z=unit(cross(f.x,spin(f.y)));
        f.y=cross(f.z,f.x);
    }
    static constexpr float gravity=9.81f;
    void spinFree(Frame& pose,float dt) {
        // Implicit midpoint on Euler's equations preserves kinetic energy.
        // Advancing the frame with its matching Cayley rotation keeps world
        // angular momentum fixed even on very slender, fast-spinning wood.
        D w0=wide(local(pose,omega)),mid=w0;
        double h=.5*dt;
        for (int i=0;i<5;i++) {
            D momentum=tensor*mid;
            D residual=tensor*(mid-w0)+simd_cross(mid,momentum)*h;
            if (simd_length_squared(residual)<1.e-29) break;
            auto column=[&](D axis,D inertia){
                return inertia+h*(simd_cross(axis,momentum)+simd_cross(mid,inertia));
            };
            Matrix jacobian{column(D{1,0,0},tensor.x),column(D{0,1,0},tensor.y),column(D{0,0,1},tensor.z)};
            D delta=jacobian.solve(residual);
            mid-=delta;
            if (simd_length_squared(delta)<1.e-23) break;
        }
        V3 q=pose.direction(narrow(mid))*float(h);
        float factor=2.f/(1.f+simd_dot(q,q));
        auto spin=[&](V3 v){return v+factor*cross(q,v+cross(q,v));};
        pose.x=unit(spin(pose.x));
        pose.z=unit(cross(pose.x,spin(pose.y)));
        pose.y=cross(pose.z,pose.x);
        omega=pose.direction(narrow(2.*mid-w0));
    }
    void drift(Frame& pose,float dt) {
        V3 next=center(pose)+(velocity-Y*(.5f*gravity*dt))*dt;
        velocity-=Y*(gravity*dt);
        // Very light separated twigs can turn substantially in a single
        // contact step. Keep Newton's solve on its local rotation branch.
        float sweep2=simd_length_squared(omega)*dt*dt;
        if (sweep2<=.16f) spinFree(pose,dt);
        else {
            int count=int(ceilf(std::min(128.f,sqrtf(sweep2)*2.5f)));
            for (int i=0;i<count;i++) spinFree(pose,dt/count);
        }
        pose.origin=next-pose.direction(localCenter);
    }

    // Gravity, external torque and the surviving fibres compete about the
    // moving hinge. Reproject momentum when the remaining band changes.
    template<class W>
    void pivot(const W& world,Frame& pose,float dt,const TimberTether& t,float angle,const std::vector<TimberNeighbor>& neighbors) {
        V3 axis=unit(t.axis);
        V3 oldVelocity=velocity,arm=center(pose)-t.anchor;
        V3 angular=inertia(pose,omega);
        float momentOfInertia=about(pose,t.anchor,axis);
        float speed=simd_dot(axis,angular+cross(arm,velocity*mass))/momentOfInertia;
        float demand=t.stiffness*angle+t.damping*speed;
        float capacity=std::max(0.f,t.limit);
        float resist=std::clamp(demand,-capacity,capacity);
        V3 load=cross(arm,-Y*(gravity*mass))+t.torque;
        float acceleration=(simd_dot(axis,load)-resist)/momentOfInertia;
        float delta=(speed+.5f*acceleration*dt)*dt;
        turn(pose,axis*delta);
        pose.origin=t.anchor-pose.direction(t.local);
        omega=axis*(speed+acceleration*dt);
        velocity=cross(omega,center(pose)-t.anchor);
        // If the crown strikes first, solve that contact along the single
        // permitted angular direction. The impact load reaches the fibres.
        gather(world,pose,nullptr,dt,neighbors);
        V3 normal{},strike{},armNew=center(pose)-t.anchor;
        float fraction=1,lever=0;
        const Contact* first=nullptr;
        for (auto& c:contacts) {
            float l=simd_dot(cross(axis,c.arm+armNew),c.normal);
            if (l*delta>=-.000001f||c.gap>=0) continue;
            float allowed=saturate(1.f-c.gap/(l*delta));
            if (allowed>=fraction) continue;
            fraction=allowed;
            normal=c.normal;strike=c.arm;lever=l;
            first=&c;
        }
        V3 hit{};
        if (fraction<1&&simd_dot(omega,axis)*lever<0) {
            turn(pose,axis*(delta*(fraction-1.f)));
            delta*=fraction;
            pose.origin=t.anchor-pose.direction(t.local);
            V3 direction=local(pose,normal);
            float compliance=branches.inverseMass(first->limb,first->bodyPoint,direction);
            float j=std::max(0.f,first->approach)/(sq(lever)/momentOfInertia+compliance);
            hit=normal*(j/dt);
            impactImpulse+=j;
            noteImpact(*first,t.anchor+armNew,j);
            branches.impulse(first->limb,first->bodyPoint,direction*j);
            omega+=axis*(j*lever/momentOfInertia);
            velocity=cross(omega,center(pose)-t.anchor);
        }
        branches.finish(dt);
        V3 force=mass*((velocity-oldVelocity)/dt+Y*gravity)-hit;
        reaction+=force;
        moment+=(inertia(pose,omega)-angular)/dt+cross(arm,force)-t.torque-cross(strike,hit);
        angleChange+=delta;
    }
    template<class W>
    void gather(const W& w,const Frame& pose,const TimberStump* stump,float dt,
                const std::vector<TimberNeighbor>& neighbors) {
        contacts.clear();
        V3 com=center(pose);
        auto add=[&](V3 p,V3 n,float gap,float radius,int limb=-1,bool rock=false,V3 material=V3{},
                     int house=-1,const TimberNeighbor* peer=nullptr){
            if (gap>(peer?.0001f:.0015f)) return;
            V3 arm=p-com;
            V3 bodyPoint=local(pose,p-pose.origin);
            V3 flex=pose.direction(branches.velocity(limb,bodyPoint,true));
            V3 relative=velocity+cross(omega,arm)+flex;
            V3 otherArm{},otherPoint{};
            if(peer&&peer->motion){
                otherArm=p-peer->motion->center(peer->pose);
                otherPoint=local(peer->pose,p-peer->pose.origin);
                relative-=peer->motion->branchVelocity(peer->pose,peer->peer.limb,p);
            }
            float impact=simd_dot(n,relative);
            float target=impact<-.72f?-.105f*impact:0;
            contacts.push_back({arm,n,{},gap,target,0,radius,-impact,limb,rock,0,material,bodyPoint,
                                house,peer,otherArm,otherPoint});
        };
        V3 stem=stump?stump->top-stump->base:V3{};
        float height=simd_length(stem);
        V3 upStem=height>0?stem/height:Y;
        auto* grain=stump?stump->wood:nullptr;
        float peak=grain?(grain->state.last+WoodGrid::relief)*grain->pitch-grain->local(stump->top).y:0;
        for (auto& s:support) {
            Frame fibre=branches.frame(pose,s.limb);
            V3 p=fibre.point(s.point);
            float r=s.radius;
            if (stump&&height>.001f) {
                V3 d=p-stump->top;
                float h=simd_dot(d,upStem);
                if (h<r+.003f+peak&&h> -height-r&&simd_length(d-upStem*h)<stump->radius+r+.003f) {
                    float closest=.0015f;
                    V3 point{},n{};
                    for (size_t k=s.first;k<s.end;k++) {
                        V3 q=p+fibre.direction(corners[k])-stump->top;
                        float axial=simd_dot(q,upStem);
                        V3 radial=q-upStem*axial;
                        float rim=simd_length(radial)-stump->radius;
                        if(axial>=closest+peak||rim>=closest||axial< -height)continue;
                        if(grain)axial=stump->gap(q+stump->top);
                        float gap=std::max(axial,rim);
                        if (gap>=closest) continue;
                        closest=gap;
                        n=axial>=rim?upStem:unit(radial);
                        point=q+stump->top;
                    }
                    if (closest<.0015f) add(point,n,closest,s.roll);
                }
            }
            // Sweep from the previous sample position. A tip moving
            // farther than its diameter in one step must still meet a roof.
            if constexpr(requires{w.timberSolids(p,r,[](V3,V3,float,int){});}) {
                V3 delta=branchVelocity(pose,s.limb,p)*dt;
                float reach=r+simd_length(delta)+.002f;
                w.timberSolids(p-delta,reach,[&](V3 surface,V3 n,float gap,int face){
                    if(gap>0||face<0)return;
                    float least=.0015f;
                    V3 material{};
                    for(size_t k=s.first;k<s.end;k++){
                        V3 q=s.point+corners[k];
                        float distance=simd_dot(fibre.point(q)-surface,n);
                        if(distance<least){least=distance;material=q;}
                    }
                    if(least<.0015f)add(fibre.point(material),n,least,s.roll,s.limb,false,material,face);
                });
            }
            float y=w.ground(p.x,p.z);
            bool stone=nearStone(w,p,r+.003f);
            if (!stone&&p.y-y>1.8f*r+.01f) continue;
            float step=.024f+.12f*r;
            float dx=w.ground(p.x-step,p.z)-w.ground(p.x+step,p.z);
            float dz=w.ground(p.x,p.z-step)-w.ground(p.x,p.z+step);
            V3 normal=unit(V3{dx,2*step,dz});
            V3 direction=local(fibre,normal);
            float limit=(y-p.y)*normal.y+.21f*r+.002f;
            float deepest[4]{.0015f,.0015f,.0015f,.0015f};
            V3 point[4]{},face[4]{},material[4]{};
            bool rock[4]{};
            for (size_t k=s.first;k<s.end;k++) {
                if (!stone&&simd_dot(corners[k],direction)>limit) continue;
                V3 q=p+fibre.direction(corners[k]);
                V3 n{};
                float base=stone?woodSupport(w,q.x,q.z,&n):w.ground(q.x,q.z);
                bool onStone=n.y>0;
                if (!onStone) n=normal;
                float gap=(q.y-base)*n.y;
                int j=int(q.x>p.x)+2*int(q.z>p.z);
                if (gap<deepest[j]) {
                    deepest[j]=gap;point[j]=q;face[j]=n;
                    rock[j]=onStone;material[j]=s.point+corners[k];
                }
            }
            for (int j=0;j<4;j++) if (deepest[j]<.0015f)
                add(point[j],face[j],deepest[j],s.roll,s.limb,rock[j],material[j]);
        }
        for(const auto& peer:neighbors){
            Frame fibre=branches.frame(pose,peer.own.limb);
            auto own=peer.own.world(fibre);
            V2 st=TimberNeighbor::closest(own,peer.peer);
            V3 center=own.at(st.x),other=peer.peer.at(st.y);
            float r=own.radius(st.x),extent=r+peer.peer.radius(st.y);
            V3 delta=center-other;
            float distance=simd_length(delta);
            if(distance>extent+.0015f)continue;
            V3 n=distance>1.e-7f?delta/distance:unit(-branchVelocity(pose,own.limb,center));
            if(simd_length_squared(n)<.25f)continue;
            V3 a=unit(own.b-own.a),b=unit(peer.peer.b-peer.peer.a);
            V3 toward=n-a*simd_dot(n,a);
            V3 opposite=n-b*simd_dot(n,b);
            float gap=distance-r*simd_length(toward)-peer.peer.radius(st.y)*simd_length(opposite);
            if(gap>.0015f)continue;
            V3 q=center-r*unit(toward);
            add(q,n,gap,r,own.limb,false,local(fibre,q-fibre.origin),-1,&peer);
        }
        rockFaces(w,pose,[&](const StoneContact::Overlap& hit,const Sample& skin) {
            Frame fibre=branches.frame(pose,skin.limb);
            add(hit.point,hit.normal,hit.gap,skin.roll,skin.limb,true,local(fibre,hit.point-fibre.origin));
        });
    }
    float effective(const Frame& pose,V3 arm,V3 n) const {
        V3 d=cross(arm,n);
        return 1.f/mass+simd_dot(d,inverseInertia(pose,d));
    }
    void collide(Frame& pose,float dt) {
        if (contacts.empty()) {branches.finish(dt);return;}
        auto coupled=[](const Contact& c) {
            return c.neighbor&&c.neighbor->motion&&(!c.neighbor->resting||c.approach>.36f);
        };
        auto push=[&](const Contact& c,V3 j) {
            velocity+=j/mass;
            omega+=inverseInertia(pose,cross(c.arm,j));
            branches.impulse(c.limb,c.bodyPoint,local(pose,j));
            if(coupled(c)){
                auto& other=*c.neighbor->motion;
                auto& f=c.neighbor->pose;
                other.velocity-=j/other.mass;
                other.omega-=other.inverseInertia(f,cross(c.otherArm,j));
                other.branches.impulse(c.neighbor->peer.limb,c.otherPoint,local(f,-j));
                if(simd_length_squared(j)>0)other.disturbed=true;
            }
        };
        auto speedAt=[&](const Contact& c){
            V3 result=velocity+cross(omega,c.arm)+pose.direction(branches.velocity(c.limb,c.bodyPoint));
            if(coupled(c)){
                auto& other=*c.neighbor->motion;
                result-=other.velocity+cross(other.omega,c.otherArm)+
                    c.neighbor->pose.direction(other.branches.velocity(c.neighbor->peer.limb,c.otherPoint));
            }
            return result;
        };
        auto response=[&](const Contact& c,V3 n){
            float result=effective(pose,c.arm,n)+branches.inverseMass(c.limb,c.bodyPoint,local(pose,n));
            if(coupled(c)){
                auto& other=*c.neighbor->motion;
                auto& f=c.neighbor->pose;
                result+=other.effective(f,c.otherArm,n)+
                    other.branches.inverseMass(c.neighbor->peer.limb,c.otherPoint,local(f,n));
            }
            return result;
        };
        // Sequential impulses solve the velocity and Coulomb friction cones
        // together. Alternate order to avoid a preferred end on a level log.
        for (int pass=0;pass<9;pass++) {
            for (size_t k=0;k<contacts.size();k++) {
                auto& c=contacts[pass&1?contacts.size()-1-k:k];
                V3 n=c.normal;
                float speed=simd_dot(n,speedAt(c));
                // Poses, axes and inertia stay fixed during velocity passes.
                // The friction direction still follows the current slip.
                if(!pass)c.normalResponse=response(c,n);
                float j=std::max(-c.normalImpulse,(c.target-speed)/c.normalResponse);
                c.normalImpulse+=j;
                push(c,n*j);
                V3 v=speedAt(c);
                V3 slip=v-n*simd_dot(v,n);
                float speed2=simd_length_squared(slip);
                V3 next=c.tangent;
                if (speed2>1.e-14f) next-=slip/response(c,unit(slip));
                float bound=.72f*c.normalImpulse;
                if (simd_length_squared(next)>bound*bound) next=unit(next)*bound;
                push(c,next-c.tangent);
                c.tangent=next;
            }
        }
        // The resistance of bark to rolling is bounded by the actual
        // normal impulse and the radius of the material touching the soil.
        float resistance=0;
        for (auto& c:contacts) {
            impactImpulse+=c.normalImpulse;
            noteImpact(c,center(pose),c.normalImpulse);
            resistance+=(.004f+.21f*c.radius)*c.normalImpulse;
        }
        V3 spin=inertia(pose,omega);
        omega*=std::max(0.f,1.f-resistance/std::max(1.e-12f,simd_length(spin)));
        branches.finish(dt);
        for(auto& c:contacts)if(branches.index(c.limb)>=0){
            V3 after=branches.frame(pose,c.limb).point(c.material);
            c.gap+=simd_dot(c.normal,after-center(pose)-c.arm);
        }
        // Position corrections use the same inertia, but remain separate
        // from velocity so deep initial overlap cannot launch the body.
        V3 shift{},rotation{};
        for (int pass=0;pass<4;pass++) for (auto& c:contacts) {
            float depth=-c.gap-simd_dot(c.normal,shift+cross(rotation,c.arm));
            if (depth<=.0002f) continue;
            V3 j=c.normal*((depth-.0002f)/effective(pose,c.arm,c.normal));
            shift+=j/mass;
            rotation+=inverseInertia(pose,cross(c.arm,j));
        }
        V3 next=center(pose)+shift;
        // This is a correction of the configuration alone. Preserve
        // spin in the principal frame. Leaving it in the old world frame
        // could turn axial spin into violent tumbling on a slender twig.
        if(simd_length_squared(rotation)>1.e-18f){
            V3 spin=local(pose,omega);
            turn(pose,rotation);
            omega=pose.direction(spin);
        }
        pose.origin=next-pose.direction(localCenter);
    }

public:
    float mass=0,quiet=0;
    V3 localCenter{},velocity{},omega{};
    V3 reaction{},moment{};
    float angleChange=0,impactImpulse=0;
    TimberStrike stoneHit,soilHit,houseHit,timberHit;
    int houseFace=-1;
    bool disturbed=false;
    BranchStrain branches;
    struct SurfaceHit {TimberStrike hit;bool stone;};
    std::vector<SurfaceHit> strikes;
    bool fitted() const {return mass>0;}
    void wake() {quiet=0;}
    V3 center(const Frame& pose) const {return pose.point(localCenter);}
    template<class W>
    float clearance(const W& world,const Frame& pose) const {
        float gap=INFINITY;
        for (auto& s:support) {
            Frame fibre=branches.frame(pose,s.limb);
            V3 p=fibre.point(s.point);
            for (size_t k=s.first;k<s.end;k++) {
                V3 q=p+fibre.direction(corners[k]);
                gap=std::min(gap,q.y-woodSupport(world,q.x,q.z));
            }
        }
        rockFaces(world,pose,[&](const StoneContact::Overlap& hit,const Sample&) {
            gap=std::min(gap,hit.gap);
        });
        return gap;
    }
    template<class W>
    bool supported(const W& world,const Frame& pose,const std::vector<TimberNeighbor>& neighbors,
                   std::vector<int>& supports){
        gather(world,pose,nullptr,0,neighbors);
        bool fixed=false;
        for(const Contact& c:contacts){
            if(c.normal.y<-.05f)continue;
            if(!c.neighbor||c.neighbor->body<0)fixed=true;
            else if(c.neighbor->resting)supports.push_back(c.neighbor->body);
        }
        contacts.clear();
        return fixed;
    }
    V3 velocityAt(const Frame& pose,V3 p) const {return velocity+cross(omega,p-center(pose));}
    V3 inertia(const Frame& pose,V3 world) const {return pose.direction(tensor*local(pose,world));}
    V3 inverseInertia(const Frame& pose,V3 world) const {return pose.direction(inverse*local(pose,world));}
    float about(const Frame& pose,V3 point,V3 axis) const {
        return std::max(1.e-12f,simd_dot(axis,inertia(pose,axis))+
                         mass*simd_length_squared(cross(center(pose)-point,axis)));
    }
    void impulse(const Frame& pose,V3 point,V3 j) {
        if (!fitted()) return;
        velocity+=j/mass;
        omega+=inverseInertia(pose,cross(point-center(pose),j));
        wake();
    }
    // Impulse work = s J.v + s^2/2 (|J|^2/m + (r x J).I^-1(r x J)).
    // Bound the work done on an already moving body, including rotation.
    V3 boundedImpulse(const Frame& pose,V3 point,V3 requested,float joules) {
        if (!fitted()||!(joules>=0)) return {};
        D j=wide(requested),torque=wide(local(pose,cross(point-center(pose),requested)));
        double a=.5*(simd_dot(j,j)/mass+simd_dot(torque,inverse*torque));
        double b=simd_dot(j,wide(velocityAt(pose,point)));
        if (!(a>0)) return {};
        if (a+b>joules) {
            double d=sqrt(b*b+4*a*joules);
            double scale=b>0?2*joules/(d+b):(d-b)/(2*a);
            requested*=float(std::clamp(scale,0.,1.));
        }
        if (simd_length_squared(requested)>0) impulse(pose,point,requested);
        return requested;
    }

    // Work alone is a loose bound for a light member hit away from its
    // mass centre. A separating contact cannot keep accepting momentum
    // from the striker. Include the effective mass at this material point.
    V3 receiveStrike(const Frame& pose,V3 point,V3 requested,float work,float incomingSpeed){
        float length=simd_length(requested);
        if(!fitted()||!(length>0))return {};
        V3 n=requested/length;
        float approach=incomingSpeed-simd_dot(velocityAt(pose,point),n);
        if(!(approach>0))return {};
        float limit=1.105f*approach/effective(pose,point-center(pose),n);
        return boundedImpulse(pose,point,n*std::min(length,limit),work);
    }

    // Drag and collisions on a spray share the same generalized velocity
    // as bark contact. Stop the reaction at zero incident speed so the
    // caller cannot inject energy by repeatedly contacting a stationary tip.
    V3 branchVelocity(const Frame& pose,int limb,V3 point) const {
        return velocityAt(pose,point)+pose.direction(branches.velocity(limb,local(pose,point-pose.origin)));
    }
    void resistBranch(const Frame& pose,int limb,V3 point,V3 requested) {
        if(branches.index(limb)<0){boundedImpulse(pose,point,requested,0);return;}
        float length=simd_length(requested);
        if(!(length>0))return;
        V3 n=requested/length;
        V3 bodyPoint=local(pose,point-pose.origin),direction=local(pose,n);
        float response=effective(pose,point-center(pose),n)+branches.inverseMass(limb,bodyPoint,direction);
        float j=std::min(length,-simd_dot(n,branchVelocity(pose,limb,point))/response);
        if(!(j>0))return;
        impulse(pose,point,n*j);
        branches.impulse(limb,bodyPoint,direction*j);
    }

    // Integrate a tapered regular polygon along each limb. Its cross-section
    // varies quadratically in area. Attached sprays contribute the measured
    // area-weighted moments of their own triangles. A detached chip without
    // a limb record must be given its own measured grams.
    bool fit(const Mesh& shape,int grams=0) {
        auto before=std::move(*this);
        *this={};
        if (shape.v.empty()||shape.v.size()%3) return false;
        Moments moments;
        V3 base=shape.limbs.empty()?shaping::bounds(shape).mid():shape.limbs.front().a;
        if (shape.limbs.empty()) {
            if (grams<1) return false;
            // An unoriented convex chip can still be integrated about its
            // interior. Preserve signed volumes on closed fracture meshes.
            D flux{};
            double total=0;
            for (size_t i=0;i<shape.v.size();i+=3) {
                V3 p=shaping::xyz(shape.v[i]);
                D n=simd_cross(wide(shaping::xyz(shape.v[i+1])-p),wide(shaping::xyz(shape.v[i+2])-p));
                flux+=n;
                total+=simd_length(n);
            }
            bool unoriented=simd_length(flux)>.0001*total;
            if (!moments.faces(shape,0,shape.v.size(),base,base,grams*.001,true,unoriented)) return false;
            surface(shape,0,shape.v.size(),.005f);
        }
        for (auto& limb:shape.limbs) {
            double kg=limb.grams*.001+limb.extraMg*1.e-6;
            size_t end=size_t(limb.first)+limb.count;
            if (end>shape.v.size()||limb.count%3||!limb.count) return false;
            if (limb.role==TreeRole::Foliage) {
                if (kg>0&&!moments.faces(shape,limb.first,end,base,limb.a,kg,false)) return false;
                continue;
            }
            skin(shape,limb);
            if (limb.netVolume>0) {
                if (!moments.faces(shape,limb.first,end,base,limb.a,kg,true)) return false;
                if(!reuseSurface(before))surface(shape,limb.first,end,skins.back().roll,skins.back().limb);
                continue;
            }
            double a=limb.r0,b=limb.r1,d=a*a+a*b+b*b;
            if (limb.sides<3||limb.sides>16||d<=0) return false;
            double t=(a*a+2*a*b+3*b*b)/(4*d);
            double t2=(a*a+3*a*b+6*b*b)/(10*d);
            double r2=3*(a*a*d+b*b*b*(a+b))/(5*d);
            D length=wide(limb.b-limb.a);
            D axis=simd_normalize(length);
            double along=simd_length_squared(length)*(t2-t*t);
            double across=r2*(2+cos(double(tau)/limb.sides))/12;
            moments.add(wide(limb.a-base)+length*t,kg);
            moments.x.x+=kg*across;moments.y.y+=kg*across;moments.z.z+=kg*across;
            moments.outer(axis,kg*(along-across));
            rings(shape,limb,narrow(axis));
        }
        if(support.empty()||!moments.finish(*this,base))return false;
        for(auto& skin:skins){
            auto& limb=shape.limbs[skin.limb];
            for(auto end:{limb.a,limb.b}){
                V3 delta=end-localCenter;
                if(simd_length_squared(delta)>reach2){
                    reach2=simd_length_squared(delta);
                    tip=delta;
                }
            }
        }
        return true;
    }

    template<class W>
    bool step(const W& world,Frame& pose,float dt,const TimberTether* hinge=nullptr,
              const TimberStump* stump=nullptr,const std::vector<TimberNeighbor>& neighbors={}) {
        stoneHit=soilHit=houseHit=timberHit={};
        houseFace=-1;
        disturbed=false;
        strikes.clear();
        branches.begin();
        if (!fitted()||!(dt>0)||!std::isfinite(dt)) return false;
        reaction=moment={};
        angleChange=impactImpulse=0;
        int steps=std::clamp(int(ceilf(std::min(dt,.5f)*240.f-.0001f)),1,120);
        float h=std::min(dt,.5f)/steps;
        for (int i=0;i<steps;i++) {
            branches.advance(h);
            if (hinge&&simd_length_squared(hinge->axis)>.01f) {
                pivot(world,pose,h,*hinge,hinge->angle+angleChange,neighbors);
                quiet=0;
                continue;
            }
            drift(pose,h);
            gather(world,pose,stump,h,neighbors);
            collide(pose,h);
            float speed2=simd_length_squared(velocity)+(simd_dot(omega,inertia(pose,omega))+branches.kineticTwice())/mass;
            // A trunk balancing on a small branch may rotate slowly
            // around its base while the crown still moves appreciably.
            speed2+=simd_length_squared(cross(omega,pose.direction(tip)));
            // A tiny splinter can repeatedly rattle between two contact
            // patches inside the solver's spatial tolerance. Account for
            // the velocity associated with settling through that distance.
            float tolerance=std::max(.0025f,.01962f/(1.f+12.f*reach2));
            if(stump&&std::any_of(contacts.begin(),contacts.end(),
                [](const Contact& c){return c.limb<0;})&&
                std::none_of(contacts.begin(),contacts.end(),
                [](const Contact& c){return c.limb>=0&&!c.neighbor&&c.normal.y>.2f;})){
                // The cut face can balance a tall crown momentarily.
                // Keep solving until its rotation really has died away.
                tolerance=std::min(tolerance,.0001f);
            }
            quiet=!contacts.empty()&&speed2<tolerance?quiet+h:0;
            if (quiet>=.18f) {
                velocity=omega={};
                branches.sleep();
                // Settle the last fraction of penetration against actual
                // bark vertices after the final elastic correction.
                float depth=-clearance(world,pose);
                if(depth>.0002f)pose.origin.y+=depth-.0002f;
                return true;
            }
        }
        reaction/=float(steps);
        moment/=float(steps);
        return false;
    }
};

}
