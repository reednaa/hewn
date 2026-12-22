#pragma once
#include "GrassBend.hpp"
#include "Artifact.hpp"
#if __APPLE__
#include <dispatch/dispatch.h>
#endif

namespace sw {

// Keep a small grid around the current body. The grid only rejects misses.
// Each contact below is an intersection with material from a visible face.
struct GrassContact {
    struct Face {
        V3 low,high;
        V3 p,normal,u,v,velocity;
        float mass;
        bool leaf;
        // Test the two tapered edges and midrib together. All three share
        // the same plane and barycentric basis.
        float hit(V3 a,V3 b,V3 left,V3 right,float& side)const{
            a-=p;b-=p;
            float da=simd_dot(a,normal),db=simd_dot(b,normal);
            float wa=simd_dot(left,normal),wb=simd_dot(right,normal);
            if((da>fabsf(wa)&&db>fabsf(wb))||(da< -fabsf(wa)&&db< -fabsf(wb)))return 2.f;
            constexpr V3 s{0,-1,1};
            V3 start=da+s*wa;
            V3 denominator=start-db-s*wb;
            auto possible=simd_abs(denominator)>1.e-10f;
            V3 t=start/simd_select(V3{1,1,1},denominator,possible);
            possible&=(t>=0.f)&(t<=1.f);
            if(!simd_any(possible))return 2.f;
            auto coord=[&](V3 axis){
                V3 from=simd_dot(a,axis)+s*simd_dot(left,axis);
                V3 to=simd_dot(b,axis)+s*simd_dot(right,axis);
                return from+(to-from)*t;
            };
            V3 x=coord(u),y=coord(v);
            possible&=(x>=0.f)&(y>=0.f)&(x+y<=1.f);
            t=simd_select(V3{2,2,2},t,possible);
            float first=simd_reduce_min(t);
            side=t.x==first?0.f:t.y==first?-1.f:1.f;
            return first;
        }
    };
    struct Cell { int head=-1;float low=INFINITY,high=-INFINITY; };
    struct Link { int index,next; };
    std::vector<Face> faces;
    std::vector<Cell> cells;
    std::vector<Link> links;
    V3 low{},high{};
    int width=0,height=0;
    float scale=0,currentMass=0;

    void clear(){
        faces.clear();
        low={INFINITY,INFINITY,INFINITY};high=-low;
    }
    static V3 xyz(const Vertex& v){return {v.x,v.y,v.z};}
    void add(V3 a,V3 b,V3 c,V3 velocity,bool leaf){
        auto lo=simd_min(a,simd_min(b,c)),hi=simd_max(a,simd_max(b,c));
        low=simd_min(low,lo);high=simd_max(high,hi);
        V3 u=b-a,v=c-a,n=cross(u,v);
        float area2=simd_length_squared(n);
        if(area2<1.e-22f)return;
        faces.push_back({lo,hi,a,unit(n),cross(v,n)/area2,cross(n,u)/area2,velocity,currentMass,leaf});
    }
    int x(float at)const{return std::clamp(int((at-low.x)*scale),0,width-1);}
    int z(float at)const{return std::clamp(int((at-low.z)*scale),0,height-1);}
    void grid(){
        scale=std::min(5.f,100.f/(.1f+std::max(high.x-low.x,high.z-low.z)));
        width=1+int((high.x-low.x)*scale);
        height=1+int((high.z-low.z)*scale);
        cells.assign(size_t(width)*height,Cell{});
        links.clear();
        for(int k=0;k<int(faces.size());k++){
            auto& f=faces[k];
            int x0=x(f.low.x),x1=x(f.high.x),z0=z(f.low.z),z1=z(f.high.z);
            for(int j=z0;j<=z1;j++)for(int i=x0;i<=x1;i++){
                auto& bin=cells[i+j*width];
                bin.low=std::min(bin.low,f.low.y);
                bin.high=std::max(bin.high,f.high.y);
                links.push_back({k,bin.head});
                bin.head=int(links.size())-1;
            }
        }
    }
    struct Touch {
        V3 point{},normal{},velocity{};
        float first=2;
        bool leaf=false;
        float mass=0;
    };
    Touch scan(const GrassRibbon& r,float retained,int id,int* visited)const{
        Touch found;
        V3 lo=r.p[0]-simd_abs(r.edge[0]),hi=r.p[0]+simd_abs(r.edge[0]);
        int n=std::min(3,int(ceilf(retained*3)));
        V3 end=r.at(retained),last=r.width(retained);
        V3 boundsLow[3],boundsHigh[3],a0=lo,b0=hi;
        for(int k=1;k<=n;k++){
            V3 p=k==n?end:r.p[k],w=simd_abs(k==n?last:r.edge[k]);
            boundsLow[k-1]=simd_min(a0,p-w);
            boundsHigh[k-1]=simd_max(b0,p+w);
            a0=p-w;b0=p+w;
            lo=simd_min(lo,a0);hi=simd_max(hi,b0);
        }
        if(simd_any(lo>high)||simd_any(hi<low))return found;
        int x0=x(lo.x),x1=x(hi.x),z0=z(lo.z),z1=z(hi.z);
        for(int j=z0;j<=z1;j++)for(int i=x0;i<=x1;i++){
            const auto& bin=cells[i+j*width];
            if(lo.y>bin.high||hi.y<bin.low)continue;
            for(int cursor=bin.head;cursor>=0;cursor=links[cursor].next){
                int index=links[cursor].index;
                if(visited[index]==id)continue;
                visited[index]=id;
                const Face& face=faces[index];
                if(simd_any(lo>face.high)||simd_any(hi<face.low))continue;
                for(int k=0;k<n;k++){
                    if(k>found.first*3)break;
                    V3 a=r.p[k],b=k+1==n?end:r.p[k+1];
                    V3 u=r.edge[k],v=k+1==n?last:r.edge[k+1];
                    if(simd_any(boundsLow[k]>face.high)||simd_any(boundsHigh[k]<face.low))continue;
                    // A narrow twig may cross an edge without touching the
                    // centre of the ribbon. All samples retain their original
                    // height on this same tapered material interval.
                    float side;
                    float t=face.hit(a,b,u,v,side);
                    if(t>1.f)continue;
                    float material=(k+t*std::min(1.f,retained*3-k))/3;
                    if(material<found.first){
                        V3 normal=face.normal.y>0?-face.normal:face.normal;
                        V3 point=blend(a+u*side,b+v*side,t);
                        found={point,normal,face.velocity,material,face.leaf,face.mass};
                    }
                }
            }
        }
        return found;
    }

    static constexpr size_t lanes=8;
    std::array<std::vector<int>,lanes> stamp;
    std::vector<int> work;
    struct Response { std::vector<GrassBend> local;int changed=0; };
    std::array<Response,lanes> response;
    template<class Meadow>
    void apply(Meadow& field,const Bed& bed,uint64_t owner,float mass){
        if(faces.empty())return;
        if(owner){
            next.back().lo=low.xz-field.maxLean;
            next.back().hi=high.xz+field.maxLean;
        }
        work.clear();
        field.visit(low.xz,high.xz,[&](auto root){
            const auto& s=field.stems[root.id];
            if(s.base.y+bed.supports[s.cell].x+root.bound*field.retained[root.id]>=low.y)
                work.push_back(root.id);
        });
        if(work.empty())return;
        grid();
        size_t jobs=1;
#if __APPLE__
        if(work.size()>=384&&faces.size()>=128)
            jobs=std::min(lanes,(work.size()+255)/256);
#endif
        // Workers only read the material geometry. The ordered commit
        // below preserves source order and byte-identical save files.
        auto solve=[&](size_t lane){
            auto& seen=stamp[lane];
            seen.assign(faces.size(),-1);
            auto& out=response[lane];
            out.local.clear();out.changed=0;
            size_t first=work.size()*lane/jobs,last=work.size()*(lane+1)/jobs;
            for(size_t j=first;j<last;j++){
                int id=work[j];
                const auto& stem=field.stems[id];
                float rise=bed.supports[stem.cell].x;
                auto pose=field.pose(id);
                GrassRibbon actual(stem,pose,field.clock,rise);
                Touch contact=scan(actual,pose.retained,id*2,seen.data());
                // A trapped blade tries to return to its free curve.
                // When that curve hits the settled trunk, keep it pinned.
                if(owner&&pose.bent()&&contact.first>1){
                    GrassRibbon free(stem,{},field.clock,rise);
                    contact=scan(free,pose.retained,id*2+1,seen.data());
                }
                if(contact.first>1)continue;
                int prior=field.flex.slot[id];
                auto& bend=out.local.emplace_back();
                if(prior>=0)bend=field.flex.records[prior];
                else bend.id=id;
                float y=stem.base.y+rise;
                float speed=simd_length(contact.velocity);
                float force=contact.leaf?std::clamp(.39f+.039f*speed,.39f,.81f):1.f;
                float severity=contact.leaf?0.f:saturate(.018f*(owner?mass:contact.mass)+.17f*speed);
                V2 slide=contact.velocity.xz*.31f+contact.normal.xz;
                V2 direction=grassUnit(slide,grassUnit(stem.shape.xy));
                float gap=std::max(.005f,(contact.point.y-y)*.84f-.006f);
                out.changed+=GrassBends::deform(bend,bed,stem,direction,gap,force,severity,.052f,owner);
            }
        };
#if __APPLE__
        if(jobs>1)dispatch_apply_f(jobs,DISPATCH_APPLY_AUTO,&solve,[](void* fn,size_t lane){
            (*static_cast<decltype(solve)*>(fn))(lane);
        });
        else
#endif
        solve(0);
        for(size_t lane=0;lane<jobs;lane++){
            auto& out=response[lane];
            for(auto& bend:out.local)field.flex.touch(bend.id)=bend;
            field.flex.revision+=out.changed;
        }
    }
    template<class Body>
    struct Sprays {
        GrassContact& brush;
        const Body& body;
        const Bed& bed;
        float reach;
        bool test(int,V3 root,float radius)const{
            int k=bed.at(root.xz);
            return k<0||root.y-bed.sample(k,root.xz)<reach+radius*1.83f;
        }
        void operator()(int limb,V3 a,V3 b,V3 c)const{
            const auto& l=body.shape.limbs[limb];
            brush.add(a,b,c,body.velocityAt(limb,l.a),true);
        }
    };
    template<class Body>
    void timber(const Body& body,const Bed& bed,float reach){
        currentMass=body.grams*.001f;
        const auto& shape=body.shape;
        for(int i=0;i<int(shape.limbs.size());i++){
            const auto& l=shape.limbs[i];
            if(l.role==TreeRole::Foliage)continue;
            auto pose=body.motion.branches.frame(body.pose,i);
            V3 a=pose.point(l.a),b=pose.point(l.b),center=(a+b)*.5f;
            int site=bed.at(center.xz);
            float margin=std::max(l.r0,l.r1)+.5f*simd_length(a-b);
            if(site>=0&&center.y-bed.sample(site,center.xz)>margin*1.83f+reach)continue;
            V3 velocity=body.velocityAt(i,(l.a+l.b)*.5f);
            auto point=[&](int j){return pose.point(xyz(shape.v[j]));};
            for(uint32_t j=l.first;j<l.first+l.count;j+=3)
                add(point(j),point(j+1),point(j+2),velocity,false);
        }
        body.leaves.triangles(shape,body.pose,body.motion.branches,Sprays<Body>{*this,body,bed,reach});
    }

    // A settled body is indexed on entry or when moved. Store its identity
    // alongside the pinned blades, so recovery begins on lift even after
    // a save/load boundary. Moving bodies are sampled at every update.
    struct Load {
        uint64_t id;
        V3 origin,axis;
        uint32_t size;
        V3 across;
        V2 lo{},hi{};
        bool revisit=false;
        bool same(const Load& other)const{
            return id==other.id&&size==other.size&&simd_all(origin==other.origin)&&
                   simd_all(axis==other.axis)&&simd_all(across==other.across);
        }
    };
    std::vector<Load> fixed,next;
    template<class Archive>
    bool archive(Archive& a,bool reading){
        a(dragId,dragged,dragAxis,dragAcross);
        bool ok=true;
        a.list(fixed,8192,[&](Load& l){
            a(l.id,l.origin,l.axis,l.size,l.across,l.lo,l.hi,l.revisit);
            ok&=l.id!=0&&l.size>0&&l.size%3==0&&simd_all(l.lo<=l.hi);
        });
        if(reading)forestRevision=resourceRevision=-1;
        return ok;
    }
    template<class Field>
    bool insert(Field& field,Load current){
        next.push_back(current);
        for(const auto& old:fixed)if(old.id==current.id){
            if(old.same(current)){
                next.back().lo=old.lo;
                next.back().hi=old.hi;
                return old.revisit;
            }
            // A carried trunk keeps its identity as it moves. Free the
            // old footprint before seating the new one, including on load.
            field.flex.release([&](uint64_t id){return id!=old.id;});
            break;
        }
        return true;
    }
    int forestRevision=-1,resourceRevision=-1;
    uint64_t dragId=0;
    V3 dragged{},dragAxis{},dragAcross{};
    template<class W,class Meadow>
    void update(const W& w,Meadow& field,float dt){
        if(field.stems.empty()||!(dt>0))return;
        const auto& forest=w.forest;
        uint64_t haul=0;
        V3 origin{},axis{},across{};
        int resources=0;
        if constexpr(requires{w.survival.revision;w.actions.haul;}){
            resources=w.survival.revision;
            auto& pull=w.actions.haul;
            haul=pull.id;origin=pull.pose.origin;axis=pull.pose.y;across=pull.pose.x;
        }
        if(!forest.active&&forestRevision==forest.revision&&resourceRevision==resources&&
           haul==dragId&&simd_all(origin==dragged)&&simd_all(axis==dragAxis)&&simd_all(across==dragAcross))return;
        forestRevision=forest.revision;
        resourceRevision=resources;
        next.clear();
        // A broken crown can contain dozens of independently moving
        // branches. Resolve them in a shared surface grid so a given
        // plant is sampled once and carries its lowest physical contact.
        clear();
        for(const auto& body:forest.wood)if(body.moving())timber(body,w.bed,field.maxLean);
        apply(field,w.bed,0,0);
        for(const auto& body:forest.wood){
            if(body.moving()||!insert(field,{body.id,body.pose.origin,body.pose.y,uint32_t(body.shape.v.size()),body.pose.x}))continue;
            clear();
            timber(body,w.bed,field.maxLean);
            apply(field,w.bed,body.id,body.grams*.001f);
        }
        if constexpr(requires{w.survival.mesh;w.actions.haul;}){
            // Resources are drawn in node order. Use their actual transformed
            // vertices so the cast shadow, slope and foot of each pole agree.
            size_t start=0;
            const auto& mesh=w.survival.mesh;
            for(const auto& n:w.survival.nodes)for(const auto& object:n.objects){
                size_t first=start;
                start+=object->shape.v.size();
                if(object->item!=Item::Log||start>mesh.v.size()||first==start)continue;
                if(!insert(field,{object->id,xyz(mesh.v[first]),xyz(mesh.v[start-1]),uint32_t(start-first),xyz(mesh.v[first+1])}))continue;
                clear();
                for(size_t i=first;i<start;i+=3)
                    add(xyz(mesh.v[i]),xyz(mesh.v[i+1]),xyz(mesh.v[i+2]),{},(mesh.v[i].attrs&255)==Leaf);
                apply(field,w.bed,object->id,object->grams*.001f);
            }
            auto log=w.survival.inv.hauled();
            if(haul&&log&&haul==log->id&&insert(field,{haul,origin,axis,uint32_t(log->shape.v.size()),across})){
                auto& pose=w.actions.haul.pose;
                V3 velocity=dragId==haul?(origin-dragged)/std::max(.001f,dt):V3{};
                auto point=[&](size_t i){return pose.point(xyz(log->shape.v[i]));};
                clear();
                for(size_t j=0;j<log->shape.v.size();j+=3)
                    add(point(j),point(j+1),point(j+2),velocity,(log->shape.v[j].attrs&255)==Leaf);
                apply(field,w.bed,haul,log->grams*.001f);
            }
        }
        dragId=haul;dragged=origin;dragAxis=axis;dragAcross=across;
        if(!std::equal(next.begin(),next.end(),fixed.begin(),fixed.end(),
                [](const auto& a,const auto& b){return a.same(b);})){
            for(const auto& old:fixed){
                auto it=std::find_if(next.begin(),next.end(),[&](const auto& x){return x.id==old.id;});
                if(it!=next.end()&&old.same(*it))continue;
                if(it==next.end())field.flex.release([&](uint64_t id){return id!=old.id;});
                // A lower support can mask a second trunk. Only re-probe
                // neighboring objects when that first load is lifted.
                for(auto& rest:next)if(rest.id!=old.id&&simd_all(rest.lo<=old.hi)&&simd_all(rest.hi>=old.lo)){
                    rest.revisit=true;
                    forestRevision=-1;
                }
            }
        }
        fixed.swap(next);
    }
};
}
