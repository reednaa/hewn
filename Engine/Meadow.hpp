#pragma once
#include "Bed.hpp"
#include "GrassContact.hpp"
#include "PlantSweep.hpp"
#include "Blossoms.hpp"
#include <utility>

namespace sw {

struct MowerPose {
    V3 center,right,front;
    float angle=0;
    V3 rotor()const{return right*cosf(angle)+front*sinf(angle);}
};
struct Mower {
    bool equipped=false,powered=false,primed=false;
    float clearance=.096f;
    static constexpr float radius=.382f;
    static constexpr float speed=tau*8.f;
    MowerPose pose{};
    static float floor(const Bed& bed,V2 p,float fallback){
        int id=bed.at(p);
        if(id<0)return fallback;
        return bed.sample(id,p);
    }
    MowerPose locate(const Bed& bed,Eye eye,float angle)const{
        V3 side=eye.right(),ahead=cross(Y,side);
        V2 p=eye.p.xz+ahead.xz*1.21f;
        float mid=floor(bed,p,eye.p.y-1.58f);
        float h[4];
        for(int j=0;j<4;j++){
            V2 q=p+side.xz*(j&1?.398f:-.398f)+ahead.xz*(j&2?.296f:-.296f);
            h[j]=floor(bed,q,mid);
        }
        // Estimate the cutting plane from the four wheel contacts.
        float dx=(h[1]-h[0]+h[3]-h[2])/(4*.398f);
        float dz=(h[2]+h[3]-h[0]-h[1])/(4*.296f);
        float y=.25f*(h[0]+h[1]+h[2]+h[3])+clearance;
        side=unit(side+Y*std::clamp(dx,-.51f,.51f));
        V3 normal=unit(cross(side,ahead+Y*std::clamp(dz,-.51f,.51f)));
        return {up(p,y),side,cross(normal,side),angle};
    }
};
struct SweepFace {
    V3 p,a,b,n;
    float inverse;
    SweepFace(V3 p,V3 q,V3 r):p(p),a(q-p),b(r-p),n(cross(a,b)){
        inverse=1.f/std::max(1.e-16f,simd_length_squared(n));
    }
    float intersect(V3 v0,V3 v1)const{
        V3 delta=v1-v0;
        float denom=simd_dot(delta,n);
        if(fabsf(denom)<1.e-11f)return 2.f;
        float t=simd_dot(p-v0,n)/denom;
        if(t<0||t>1)return 2.f;
        V3 q=v0-p+delta*t;
        float u=simd_dot(cross(q,b),n)*inverse;
        float v=simd_dot(cross(a,q),n)*inverse;
        if(u<-.00001f||v<-.00001f||u+v>1.00001f)return 2.f;
        return t;
    }
};
struct Meadow {
    std::vector<Stem> stems;
    std::vector<float> retained;
    GrassBends flex;
    GrassContact contact;
    Blossoms flowers;
    GrassPose pose(int id)const{return flex.pose(id,retained[id]);}
    template<class Archive>bool archive(Archive& a,bool reading){
        if(!flex.archive(a,reading)||!contact.archive(a,reading))return false;
        for(const auto& b:flex.records){
            if(retained[b.id]<=0)return false;
            if(b.pin&&std::none_of(contact.fixed.begin(),contact.fixed.end(),
                 [&](const auto& load){return load.id==b.pin;}))return false;
        }
        return true;
    }
    template<class W>
    requires requires(const W& world){world.bed;}
    void advance(const W& world,Eye eye,double dt){
        int change=flex.revision;
        if constexpr(requires{world.forest.wood;})contact.update(world,*this,float(dt));
        if(change!=flex.revision)++revision;
        integrate(world.bed,eye,dt,[&](V2 q,float soil){
            return surface(world,q,soil);
        });
    }
    struct Root { V2 p; float bound; int id; };
    std::vector<Root> candidates;
    std::vector<int> uprooted;
    bool expanded=false;
    int stride=Layout::across,lines=Layout::down;
    V2 startGrid{Layout::x0,Layout::z0};
    std::vector<int> checked=std::vector<int>(Layout::across*Layout::down);
    void expand(){
        expanded=true;stride=lines=Bed::wide;startGrid={-WorldSpec::half,-WorldSpec::half};
        checked.resize(stride*lines);bins.resize(stride*lines);
    }
    int landingRevision=0;
    float maxLean=0;
    std::vector<std::vector<Root>> bins=std::vector<std::vector<Root>>(Layout::across*Layout::down);
    std::vector<Cutting> airborne,settled;
    std::vector<Cutting> outside;
    int cuts=0,revision=0,bedRevision=0;
    float clock=0;
    double remainder=0;
    Mower mower;
    RNG random{31973};
    bool plant(const Bed& bed,V2 p,V2 tip,V2 normal,float height,C color){
        int k=bed.at(p);
        if(k<0)return false;
        int bin=expanded?Bed::patchOf(bed.cells[k].source):Layout::block(k%Layout::cols,k/Layout::cols);
        float y=bed.sample(k,p)-.008f;
        stems.push_back({V4{p.x,y,p.y,height},V4{tip.x,tip.y,normal.x,normal.y},
                         color,k,height*.169f,p.x*1.53f+p.y*.841f});
        retained.push_back(1.f);
        flex.slot.push_back(-1);
        // The two wind waves sum to at most 1.44. The lean and sway
        // curves and their linear segments are bounded by t on [0,1].
        float bound=0;
        for(int j=0;j<3;j++)bound+=simd_length(stems.back().segment(j));
        bound=std::max(bound,simd_length(tip)+1.58f*stems.back().bend);
        bins[bin].push_back({p,bound,int(stems.size())-1});
        maxLean=std::max(maxLean,bound);
        return true;
    }
    template<class Keep>
    void germinate(Keep&& keep){
        std::vector<int> remap(stems.size(),-1);
        size_t write=0;
        for(size_t i=0;i<stems.size();i++)if(keep(stems[i])){
            remap[i]=int(write);
            stems[write++]=stems[i];
        }
        stems.resize(write);
        retained.resize(write);
        flex.slot.resize(write);
        maxLean=0;
        for(auto& bin:bins){
            std::erase_if(bin,[&](auto& root){return remap[root.id]<0;});
            for(auto& root:bin){
                root.id=remap[root.id];
                maxLean=std::max(maxLean,root.bound);
            }
        }
    }
    GrassRibbon ribbon(const Bed& bed,int id)const{
        const auto& s=stems[id];
        return {s,pose(id),clock,bed.supports[s.cell].x};
    }
    template<class Visit>
    void visit(V2 lo,V2 hi,Visit&& test)const{
        constexpr float scale=float(Layout::perMetre)/Layout::tile;
        V2 a=(lo-startGrid-maxLean)*scale;
        V2 b=(hi-startGrid+maxLean)*scale;
        int x0=std::max(0,int(floorf(a.x))),x1=std::min(stride-1,int(floorf(b.x)));
        int z0=std::max(0,int(floorf(a.y))),z1=std::min(lines-1,int(floorf(b.y)));
        for(int z=z0;z<=z1;z++)for(int x=x0;x<=x1;x++)
            for(const auto& root:bins[x+stride*z]){
                float cut=retained[root.id];
                if(cut<=0)continue;
                float r=root.bound*cut+simd_length(stems[root.id].shape.zw);
                if(simd_any(root.p+r<lo)||simd_any(root.p-r>hi))continue;
                test(root);
            }
    }
    // An actual footfall loads a rounded sole at the terrain surface.
    // Taller blades outside it may also brush the moving shin.
    void footprint(const Bed& bed,V2 foot,V2 forward,float speed,float landing,
                   float carried=0,float lift=0){
        forward=grassUnit(forward);
        int cell=bed.at(foot);
        if(cell<0)return;
        V2 right{forward.y,-forward.x};
        float heel=bed.sample(cell,foot);
        int before=flex.revision;
        visit(foot-.18f,foot+.18f,[&](const Root& root){
            int id=root.id;
            const auto& stem=stems[id];
            V2 d=root.p-foot;
            float along=simd_dot(d,forward),side=simd_dot(d,right);
            float width=blend(.042f,.058f,saturate(along*6+.5f));
            V2 nearest=d-forward*std::clamp(along,-.08f,.09f);
            bool sole=lift<=0&&simd_length_squared(nearest)<sq(width);
            float baseY=stem.base.y+bed.supports[stem.cell].x;
            if(fabsf(baseY-heel)>.19f)return;
            float amount=1,impact=saturate((speed-1.f)*.182f+landing*.41f+carried*.011f);
            V2 outward=forward*(.62f+.11f*speed)+right*std::clamp(side*15.f,-.91f,.91f);
            float gap=.011f;
            if(!sole){
                GrassRibbon r=ribbon(bed,id);
                float hit=INFINITY;
                for(int k=0;k<3&&retained[id]*3.f>k;k++){
                    V3 a=r.p[k],b=r.at(std::min(retained[id],(k+1)/3.f)),delta=b-a;
                    float bottom=heel+lift-.01f,top=heel+lift+.44f;
                    if(std::max(a.y,b.y)<bottom||std::min(a.y,b.y)>top)continue;
                    float t=simd_dot(foot-a.xz,delta.xz)/std::max(1.e-10f,simd_length_squared(delta.xz));
                    // Keep only the portion level with the shin. A low
                    // seedling fits under the moving foot until it lands.
                    if(fabsf(delta.y)>.000001f){
                        float lo=(bottom-a.y)/delta.y,hi=(top-a.y)/delta.y;
                        t=std::clamp(t,std::min(lo,hi),std::max(lo,hi));
                    }
                    V3 q=blend(a,b,saturate(t));
                    if(simd_distance_squared(q.xz,foot)<sq(.067f))hit=std::min(hit,q.y-baseY);
                }
                if(!std::isfinite(hit))return;
                gap=std::max(.015f,hit*.53f);
                outward=grassUnit(d,forward)+forward*.46f;
                amount=.5f;
                impact=0;
            }
            float duration=std::clamp(.394f-.061f*speed,.082f,.38f);
            flex.press(bed,stem,id,outward,gap,amount,impact,duration);
        });
        if(before!=flex.revision)++revision;
    }
    template<class W>
    void stepOnGrass(const W& world,V2 foot,V2 forward,float speed,float landing,float lift=0){
        float carried=0;
        if constexpr(requires{world.floor(foot);world.ground(foot.x,foot.y);})
            if(world.floor(foot)>world.ground(foot.x,foot.y)+.02f)return;
        if constexpr(requires{world.survival.inv.grams();})carried=world.survival.inv.grams()*.001f;
        footprint(world.bed,foot,forward,speed,landing,carried,lift);
    }
    int64_t weight(const Cutting& c)const{
        const auto& stem=stems[c.source];
        auto head=flowers.find(c.source);
        return stem.micrograms(c.hi)-stem.micrograms(c.lo)+(head&&c.hi==1?head->micrograms:0);
    }
    int64_t standing()const{
        int64_t n=0;
        for(size_t i=0;i<stems.size();i++)n+=stems[i].micrograms(retained[i]);
        for(int i=0;i<int(flowers.heads.size());i++)
            if(retained[flowers.first+i]==1)n+=flowers.heads[i].micrograms;
        return n;
    }
    int64_t total()const{
        int64_t n=standing();
        for(auto& c:outside)n+=weight(c);
        for(auto& c:airborne)n+=weight(c);
        for(auto& c:settled)n+=weight(c);
        return n;
    }
    bool conserved()const{
        // A cut keeps the exact original blade interval. Ordered by
        // source, all the fragments must tile [retained,1] without gaps.
        struct Piece {int id;float lo,hi;};
        std::vector<Piece> pieces;
        if(retained.size()!=stems.size())return false;
        for(auto* pile:{&airborne,&settled,&outside})for(auto& c:*pile){
            if(c.source<0||c.source>=int(stems.size())||!(c.lo>=0&&c.lo<c.hi&&c.hi<=1))return false;
            pieces.push_back({c.source,c.lo,c.hi});
        }
        if(int(pieces.size())!=cuts)return false;
        std::sort(pieces.begin(),pieces.end(),[](const Piece& a,const Piece& b){
            return a.id==b.id?a.lo<b.lo:a.id<b.id;
        });
        auto top=retained;
        for(auto& part:pieces){
            if(part.lo!=top[part.id])return false;
            top[part.id]=part.hi;
        }
        return std::all_of(top.begin(),top.end(),[](float h){return h==1;});
    }
    void sever(int id,float fraction,V3 base,V3 tip,V3 impulse){
        float old=retained[id];
        if(old<=fraction)return;
        auto source=pose(id);
        V3 p=blend(base,tip,.5f);
        V3 axis=unit(tip-base);
        if(simd_length_squared(axis)<.9f)axis=Y;
        GrassRibbon ribbon(stems[id],source,clock);
        V3 side=grassAcross(axis,ribbon.width(fraction));
        airborne.push_back({id,fraction,old,p,impulse,axis,random.range(-13.f,13.f),0.f,
                            source,clock,side});
        retained[id]=fraction;
        if(!fraction)flex.erase(id);
        ++cuts;
        ++revision;
    }
    // Grass yields before the blade stops against a hard surface. Follow
    // each actual cutting point up to that time. The coordinate on the
    // two triangles of a ribbon gives the precise retained interval.
    template<class Edge,class Pose>
    void slice(const Bed& bed,const Edge& blade,const Pose& before,const Pose& after,
               float seconds,float stop){
        if(stems.empty()||stop<=0||seconds<=0||blade.samples.empty())return;
        struct Travel {V3 begin,ray;};
        std::vector<Travel> path;
        V3 lo{INFINITY,INFINITY,INFINITY},hi=-lo;
        for(V3 p:blade.samples){
            V3 a=before.point(p),ray=after.point(p)-a;
            if(simd_dot(ray,before.x)*blade.cutting<1.8f*seconds)continue;
            path.push_back({a,ray});
            V3 b=a+ray*stop;
            lo=simd_min(lo,simd_min(a,b));hi=simd_max(hi,simd_max(a,b));
        }
        if(path.empty())return;
        visit(lo.xz,hi.xz,[&](const Root& root){
            int id=root.id;
            const Stem& s=stems[id];
            float y=s.base.y+bed.supports[s.cell].x;
            if(y+root.bound<lo.y||y-root.bound>hi.y)return;
            GrassRibbon live=ribbon(bed,id);
            float fraction=retained[id],first=stop;
            V3 flight{};
            for(int k=0;k<3&&float(k)<retained[id]*3;k++){
                float low=k/3.f,high=std::min(retained[id],(k+1)/3.f);
                V3 a=live.p[k],b=live.at(high),w=live.edge[k],v=live.width(high);
                if(std::max(a.y,b.y)<lo.y||std::min(a.y,b.y)>hi.y)continue;
                SweepFace facets[]={{a-w,a+w,b-v},{b-v,b+v,a+w}};
                for(auto& motion:path)for(int side=0;side<2;side++){
                    auto& f=facets[side];
                    float t=f.intersect(motion.begin,motion.begin+motion.ray);
                    if(t>first)continue;
                    float coordinate=simd_dot(cross(f.a,motion.begin-f.p+motion.ray*t),f.n)*f.inverse;
                    float depth=blend(low,high,saturate(side?1-coordinate:coordinate));
                    if((retained[id]-depth)*s.base.w<.0001f)continue;
                    fraction=depth;first=t;
                    flight=motion.ray*(.16f/seconds);
                }
            }
            if(fraction<retained[id]){
                fraction=s.interfaceAt(fraction);
                if(simd_length_squared(flight)>6.25f)flight=unit(flight)*2.5f;
                sever(id,fraction,live.at(fraction),live.at(retained[id]),flight+Y*.32f);
            }
        });
    }
    // A loose strip can be hit again. Split only at a material interface
    // inside the current interval. The flower, if any, stays with the tip.
    bool recut(PlantSweep& sweep,Cutting& c,Cutting& other){
        auto& stem=stems[c.source];
        auto head=c.hi==1?flowers.find(c.source):nullptr;
        float reach=(stem.base.w+simd_length(stem.shape.xy)+2.6f*stem.bend)*(c.hi-c.lo)
                   +simd_length(stem.shape.zw)+(head?head->radius:0);
        if(!sweep.near(c.p-reach,c.p+reach))return false;
        ClippedRibbon ribbon(stem,c);
        PlantSweep::Hit hit;
        float depth=c.hi;
        for(int k=1;k<ribbon.count;k++){
            V3 a=ribbon.p[k-1],b=ribbon.p[k],u=ribbon.edge[k-1],v=ribbon.edge[k];
            auto face=[&](V3 p,V3 q,V3 r,float start,float end){
                PlantSweep::Hit h;
                sweep.triangle(p,q,r,h);
                if(!h.valid()||h.at>=hit.at)return;
                V3 n=cross(q-p,r-p);
                float t=simd_dot(n,cross(q-p,h.point-p))/std::max(1.e-20f,simd_length_squared(n));
                depth=blend(start,end,saturate(t));
                hit=h;
            };
            face(a-u,a+u,b-v,ribbon.t[k-1],ribbon.t[k]);
            face(b-v,b+v,a+u,ribbon.t[k],ribbon.t[k-1]);
        }
        if(head){
            PlantSweep::Hit petal;
            flowers.test(*head,Blossoms::frame(ribbon),sweep,petal);
            if(petal.valid()&&petal.at<hit.at){
                hit=petal;
                depth=1.f-1.f/stem.cells();
            }
        }
        if(!hit.valid())return false;
        float at=stem.interfaceAt(depth);
        if(at<=c.lo||at>=c.hi)return false;
        V3 relative=hit.velocity-c.velocity;
        float speed=simd_length(relative),kg=weight(c)*1.e-9f;
        float work=std::min(.5f*kg*sq(speed),sweep.energy-sweep.spent);
        float cost=stem.shearWork(at);
        if(speed<=1.8f||work<=cost||kg<=0)return false;
        Cutting tip=ribbon.interval(c,at,c.hi),base=ribbon.interval(c,c.lo,at);
        if(!weight(tip)||!weight(base))return false;
        float impulse=std::min({2.6f,speed*.24f,sqrtf((work-cost)/kg)});
        V3 launch=unit(up(relative.xz,std::max(relative.y,.25f*speed)))*impulse;
        tip.velocity+=launch;
        base.velocity+=launch*.45f;
        tip.spin+=random.range(-6.f,6.f);
        base.spin+=random.range(-6.f,6.f);
        tip.age=base.age=0;
        sweep.spent+=cost+kg*sq(impulse);
        ++cuts;++revision;++sweep.torn;
        c=base;other=tip;
        return true;
    }
    void kick(PlantSweep& sweep){
        if(sweep.path.empty()||sweep.energy<=sweep.spent)return;
        if(sweep.sharp){
            // Visit only pieces present before the sweep. Never hit a
            // newborn seam a second time with the same cutting edge.
            size_t count=airborne.size();
            for(size_t i=0;i<count;i++){
                Cutting tip;
                if(airborne[i].age>0&&recut(sweep,airborne[i],tip))airborne.push_back(tip);
            }
        }
        if(settled.empty())return;
        int before=int(settled.size());
        for(size_t j=0;j<settled.size();){
            auto& c=settled[j];
            Cutting tip;
            if(sweep.sharp&&recut(sweep,c,tip)){
                airborne.push_back(c);airborne.push_back(tip);
                settled[j]=settled.back();settled.pop_back();
                continue;
            }
            auto& stem=stems[c.source];
            float r=(stem.base.w+simd_length(stem.shape.xy)+stem.bend*1.5f)*(c.hi-c.lo)
                     +simd_length(stem.shape.zw);
            auto head=c.hi==1?flowers.find(c.source):nullptr;
            if(head)r+=head->radius;
            if(!sweep.near(c.p-r,c.p+r)){++j;continue;}
            ClippedRibbon ribbon(stem,c);
            PlantSweep::Hit hit;
            for(int k=1;k<ribbon.count;k++){
                V3 a=ribbon.p[k-1],b=ribbon.p[k],u=ribbon.edge[k-1],v=ribbon.edge[k];
                sweep.triangle(a-u,a+u,b-v,hit);
                sweep.triangle(b-v,b+v,a+u,hit);
            }
            if(head)flowers.test(*head,Blossoms::frame(ribbon),sweep,hit);
            float kg=weight(c)*1.e-9f;
            if(!hit.valid()||kg<=0||sweep.energy-sweep.spent<=kg*.01f){++j;continue;}
            float speed=std::min({3.1f,.51f*simd_length(hit.velocity),sqrtf((sweep.energy-sweep.spent)/kg)});
            if(speed<.08f){++j;continue;}
            c.velocity=unit(up(hit.velocity.xz,std::max(hit.velocity.y,speed*1.12f)))*speed;
            c.spin=random.range(-12.f,12.f);
            c.age=0;
            sweep.spent+=kg*speed*speed;
            airborne.push_back(c);
            settled[j]=settled.back();
            settled.pop_back();
        }
        if(int(settled.size())!=before)++landingRevision;
    }
    void brush(const Bed& bed,PlantSweep& sweep,bool onlyHeads=false){
        kick(sweep);
        if(stems.empty()||sweep.path.empty())return;
        int change=flex.revision;
        visit(sweep.bounds.lo.xz,sweep.bounds.hi.xz,[&](const Root& root){
            int id=root.id;
            const auto& stem=stems[id];
            auto head=retained[id]==1?flowers.find(id):nullptr;
            if(onlyHeads&&!head)return;
            float y=stem.base.y+bed.supports[stem.cell].x;
            if(y+root.bound<sweep.bounds.lo.y||y-root.bound>sweep.bounds.hi.y)return;
            GrassRibbon live=ribbon(bed,id);
            PlantSweep::Hit hit;
            float depth=1;
            if(head){
                flowers.test(*head,Blossoms::frame(live),sweep,hit);
                if(hit.valid())depth=1.f-1.f/stem.cells();
            }
            if(!onlyHeads)for(int k=0;k<3&&k<retained[id]*3;k++){
                float low=k/3.f,high=std::min(retained[id],(k+1)/3.f);
                V3 a=live.p[k],b=live.at(high),w=live.edge[k],v=live.width(high);
                PlantSweep::Hit h;
                sweep.triangle(a-w,a+w,b-v,h);
                sweep.triangle(b-v,b+v,a+w,h);
                if(h.valid()&&(!hit.valid()||h.at<hit.at)){
                    hit=h;
                    V3 d=b-a;
                    depth=blend(low,high,saturate(simd_dot(h.point-a,d)/std::max(1.e-12f,simd_dot(d,d))));
                }
            }
            if(!hit.valid())return;
            float v=simd_length(hit.velocity);
            float kg=(stem.micrograms(retained[id])+(head?head->micrograms:0))*1.e-9f;
            float work=std::min(.5f*kg*sq(v),sweep.energy-sweep.spent);
            float at=stem.interfaceAt(depth);
            float cost=stem.shearWork(at);
            if(sweep.sharp&&v>1.8f&&work>cost){
                depth=at;
                if(depth>=retained[id])return;
                float launch=std::min({2.7f,v*.17f,sqrtf((work-cost)/std::max(kg,1.e-9f))});
                V3 flight=unit(hit.velocity+Y*(.12f*v))*launch;
                sever(id,depth,live.at(depth),live.at(retained[id]),flight);
                sweep.spent+=cost+kg*sq(launch);
                ++sweep.torn;
            }else if(work>0){
                flex.press(bed,stem,id,hit.velocity.xz,std::max(.008f,(hit.point.y-y)*.46f),
                           saturate(v*.19f),saturate((v-3.f)*.09f),.136f);
                sweep.spent+=work*.075f;
                ++sweep.bent;
            }
        });
        if(change!=flex.revision)++revision;
    }
    void gather(const Bed& bed,V3 a,V3 b){
        // All three sub-steps fit inside the capsule from a to b.
        // Preserve bin and stem order for deterministic ejection.
        candidates.clear();
        float reach=Mower::radius+.0002f+simd_distance(a,b);
        int x=int((b.x-startGrid.x)*bed.perMetre),z=int((b.z-startGrid.y)*bed.perMetre);
        int span=int((reach+maxLean)*bed.perMetre)+2;
        for(int j=std::max(0,(z-span)/bed.tile);j<=std::min(lines-1,(z+span)/bed.tile);j++)
        for(int i=std::max(0,(x-span)/bed.tile);i<=std::min(stride-1,(x+span)/bed.tile);i++)
        for(auto root:bins[i+stride*j]){
            if(simd_length_squared(root.p-b.xz)>sq(reach+root.bound))continue;
            const auto& s=stems[root.id];
            if(!pose(root.id).bent())root.bound=simd_length(s.shape.xy)+1.58f*s.bend;
            root.bound*=retained[root.id];
            if(retained[root.id]>0&&simd_length_squared(root.p-b.xz)<=sq(reach+root.bound))
                candidates.push_back(root);
        }
    }
    void sweep(const Bed& bed,const MowerPose& prev,const MowerPose& next){
        V3 a=prev.center,b=next.center;
        V3 s=prev.rotor()*Mower::radius,t=next.rotor()*Mower::radius;
        SweepFace faces[4]={{a,a+s,b+t},{a,b+t,b},{a,a-s,b-t},{a,b-t,b}};
        V3 plane=unit(cross(next.right,next.front));
        const V2 near=b.xz;
        V2 acrossRotor=simd_normalize(V2{-t.z,t.x});
        float width=fabsf(simd_dot((a-b).xz,acrossRotor))+fabsf(simd_dot(s.xz,acrossRotor))+.0001f;
        float low=std::min(a.y-fabsf(s.y),b.y-fabsf(t.y))-.0001f;
        float high=std::max(a.y+fabsf(s.y),b.y+fabsf(t.y))+.0001f;
        for(auto root:candidates){
            // Reject roots outside a conservative swept strip before
            // evaluating wind or doing up to twelve triangle tests.
            if(fabsf(simd_dot(root.p-near,acrossRotor))>width+root.bound)continue;
            int id=root.id;
            const Stem& stem=stems[id];
            float offset=bed.supports[stem.cell].x;
            auto state=pose(id);
            if(!state.bent()&&(stem.base.y+offset>high||stem.base.y+offset+stem.base.w*retained[id]<low))continue;
            float hit=retained[id];
            GrassRibbon ribbon(stem,state,clock,offset);
            V3 last=ribbon.p[0];
            V3 contact{},tip{};
            for(int k=0;k<3;k++){
                V3 end=ribbon.p[k+1];
                // Only spans crossing the rotor's vertical sweep can meet
                // any of its four triangles. Later spans cannot precede a
                // hit already found closer to the root.
                if(float(k)<hit*3.f&&std::max(last.y,end.y)>=low&&std::min(last.y,end.y)<=high){
                    float local=2.f;
                    for(auto& face:faces)local=std::min(local,face.intersect(last,end));
                    if(local<=1&&float(k)+local<hit*3.f)hit=(k+local)/3.f;
                }
                tip=blend(last,end,saturate(3.f*retained[id]-k));
                if(3.f*retained[id]<=k+1)break;
                last=end;
            }
            if((retained[id]-hit)*stem.base.w<.005f)continue;
            hit=stem.interfaceAt(hit);
            if(hit>=retained[id])continue;
            contact=ribbon.at(hit);
            V3 tangent=cross(plane,contact-b);
            V3 impulse=tangent*(Mower::speed*.062f)+plane*random.range(.39f,1.27f);
            impulse+=next.right*random.range(.19f,.73f);
            sever(id,hit,contact,tip,impulse);
        }
    }
    template<class W>static float surface(const W& world,V2 p,float soil){
        if constexpr(requires{world.stoneContact.height(world,p,soil);})
            soil=world.stoneContact.height(world,p,soil);
        if constexpr(requires{world.housing.floor(p,soil);})
            soil=world.housing.floor(p,soil);
        return soil;
    }
    template<class Height>
    float support(const Bed& bed,const Cutting& c,float floor,Height level)const{
        ClippedRibbon ribbon(stems[c.source],c);
        float lift=-INFINITY;
        for(int k=0;k<ribbon.count;k++){
            for(float side:{-1.f,1.f}){
                auto q=ribbon.p[k]+ribbon.edge[k]*side;
                int id=bed.at(q.xz);
                float soil=id<0?floor:bed.sample(id,q.xz);
                lift=std::max(lift,level(q.xz,soil)-q.y);
            }
        }
        if(c.hi==1)if(auto head=flowers.find(c.source)){
            auto f=Blossoms::frame(ribbon);
            for(int j=head->first;j<head->end;j++){
                V3 q=f.point(flowers.points[j].p);
                int id=bed.at(q.xz);
                lift=std::max(lift,level(q.xz,id<0?floor:bed.sample(id,q.xz))-q.y);
            }
        }
        return c.p.y+lift+.002f;
    }
    // Normal pressure on a broad face and skin friction along it have
    // different drag coefficients. Integrate quadratic drag in relative
    // air speed. Even a very fast ejection cannot reverse through zero.
    void drift(Cutting& c,V3 wind,float dt)const{
        V3 n=unit(cross(c.axis,c.transverse));
        V3 v=c.velocity-wind;
        float vn=simd_dot(v,n);
        V3 tangent=v-vn*n;
        // 36 grams per square metre for grass. A bloom catches the wind
        // across several petal normals irrespective of the stem angle.
        float normal=.6125f/.036f,skin=.052f*normal;
        if(c.hi==1)if(auto head=flowers.find(c.source)){
            float fraction=head->micrograms/float(std::max<int64_t>(1,weight(c)));
            normal=blend(normal,.6125f/.028f*.57f,fraction);
            skin=blend(skin,.6125f/.028f*.57f,fraction);
        }
        c.velocity=wind+n*(vn/(1.f+dt*normal*fabsf(vn)))+
                   tangent/(1.f+dt*skin*simd_length(tangent));
    }
    template<class Height>
    void fall(const Bed& bed,float dt,Height surface){
        for(size_t j=0;j<airborne.size();){
            auto& c=airborne[j];
            c.age+=dt;
            c.velocity.y-=9.81f*dt;
            int under=bed.at(c.p.xz);
            float gap=under<0?0.f:c.p.y-bed.sample(under,c.p.xz);
            drift(c,plantWind(c.p,clock,gap),dt);
            c.p+=c.velocity*dt;
            V3 speed=unit(c.velocity);
            float angle=c.spin*dt;
            float sine=sinf(angle),cosine=cosf(angle);
            auto turn=[&](V3 v){return v*cosine+cross(speed,v)*sine+speed*((1-cosine)*simd_dot(v,speed));};
            c.axis=unit(turn(c.axis));
            c.transverse=grassAcross(c.axis,turn(c.transverse));
            int id=bed.at(c.p.xz);
            if(id<0){
                outside.push_back(c);
            }else{
                float h=surface(c.p.xz,bed.sample(id,c.p.xz));
                float span=stems[c.source].base.w*(c.hi-c.lo);
                float reach=span+simd_length(stems[c.source].shape.xy)*(c.hi-c.lo);
                if(c.hi==1)if(auto head=flowers.find(c.source))reach+=head->radius;
                if(c.p.y>h+reach+.012f||c.p.y>support(bed,c,h,surface)){++j;continue;}
                V2 lay=c.axis.xz;
                if(simd_length_squared(lay)<.000001f)lay=c.velocity.xz;
                if(simd_length_squared(lay)<.000001f)lay=V2{1,0};
                lay=simd_normalize(lay);
                auto level=[&](V2 q){
                    int k=bed.at(q);
                    return k<0?h:surface(q,bed.sample(k,q));
                };
                float half=std::max(.016f,.5f*span);
                float rise=level(c.p.xz+lay*half)-level(c.p.xz-lay*half);
                c.axis=unit(up(lay*2.f*half,rise));
                c.transverse=unit(cross(c.axis,Y));
                c.p.y=support(bed,c,h,surface);
                c.velocity=V3{0,0,0};
                settled.push_back(c);
            }
            airborne[j]=airborne.back();
            airborne.pop_back();
        }
    }
    // A contact point can disappear under a cutting. Lifting ground
    // pushes the same strip up. A void restores its free trajectory.
    template<class Height,class Affected>
    void resettle(const Bed& bed,Height surface,Affected affected){
        bool moved=false;
        for(size_t j=0;j<settled.size();){
            auto& c=settled[j];
            if(!affected(c)){++j;continue;}
            int id=bed.at(c.p.xz);
            if(id<0){++j;continue;}
            float level=support(bed,c,bed.sample(id,c.p.xz),surface);
            float gap=c.p.y-level;
            if(gap>.003f){
                c.age=0;c.velocity={};
                airborne.push_back(c);
                settled[j]=settled.back();
                settled.pop_back();moved=true;
            }else{
                if(fabsf(gap)>.00001f){c.p.y=level;moved=true;}
                ++j;
            }
        }
        if(moved)++landingRevision;
    }
    template<class W>void rockChanged(const W& world,V2 low,V2 high){
        resettle(world.bed,[&](V2 p,float h){return surface(world,p,h);},[&](const Cutting& c){
            auto& s=stems[c.source];
            float r=s.base.w+simd_length(s.shape.xy);
            return simd_all(c.p.xz+r>=low)&&simd_all(c.p.xz-r<=high);
        });
    }
    template<class Height>
    void disturbed(const Bed& bed,Height surface){
        if(bedRevision==bed.revision)return;
        bedRevision=bed.revision;
        uprooted.clear();
        std::vector<uint8_t> changed(bins.size());
        constexpr float tile=Layout::pitch*Layout::tile;
        int margin=int(ceilf((maxLean+Layout::pitch*2.f)/tile));
        for(int j=0;j<int(bins.size());j++){
            int stamp=expanded?bed.stamps[j]:bed.patches[j].revision;
            if(checked[j]==stamp)continue;
            checked[j]=stamp;
            if(!settled.empty()){
                int x=j%stride,z=j/stride;
                for(int y=std::max(0,z-margin);y<=std::min(lines-1,z+margin);y++)
                    for(int i=std::max(0,x-margin);i<=std::min(stride-1,x+margin);i++)
                        changed[y*stride+i]=1;
            }
            for(auto root:bins[j]){
                if(bed.supports[stems[root.id].cell].y>.025f&&retained[root.id]>0)
                    uprooted.push_back(root.id);
            }
        }
        std::sort(uprooted.begin(),uprooted.end());
        for(int id:uprooted){
            const Stem& stem=stems[id];
            V2 support=bed.supports[stem.cell];
            GrassRibbon ribbon(stem,pose(id),clock,support.x);
            sever(id,0,ribbon.p[0],ribbon.at(retained[id]),V3{random.range(-.41f,.41f),.62f,random.range(-.44f,.44f)});
        }
        resettle(bed,surface,[&](const Cutting& c){
            int x=std::clamp(int((c.p.x-startGrid.x)/tile),0,stride-1);
            int z=std::clamp(int((c.p.z-startGrid.y)/tile),0,lines-1);
            return changed[z*stride+x];
        });
    }
    void advance(const Bed& bed,Eye eye,double dt){
        integrate(bed,eye,dt,[](V2,float soil){return soil;});
    }
    template<class Height>
    void integrate(const Bed& bed,Eye eye,double dt,Height surface){
        disturbed(bed,surface);
        int change=flex.revision;
        constexpr double tick=1./120.;
        remainder+=dt;
        while(remainder>=tick-1.e-9){
            clock+=float(tick);
            remainder-=tick;
            if(mower.equipped){
                float angle=mower.pose.angle+(mower.powered?Mower::speed*tick:0.f);
                auto next=mower.locate(bed,eye,fmodf(angle,tau));
                if(mower.primed&&mower.powered&&simd_distance(mower.pose.center,next.center)<.57f){
                    // Bound the chord error at the tip. Without this step a
                    // change in rotor phase misses blades near the outer rim.
                    gather(bed,mower.pose.center,next.center);
                    MowerPose previous=mower.pose;
                    constexpr int steps=3;
                    for(int sub=1;sub<=steps;sub++){
                        float q=float(sub)/steps;
                        MowerPose sample{blend(mower.pose.center,next.center,q),
                            unit(blend(mower.pose.right,next.right,q)),unit(blend(mower.pose.front,next.front,q)),
                            blend(mower.pose.angle,angle,q)};
                        sweep(bed,previous,sample);
                        previous=sample;
                    }
                }
                mower.primed=true;
                mower.pose=next;
            }else mower.primed=false;
            if(!airborne.empty())fall(bed,tick,surface);
            if(!flex.records.empty())flex.relax(stems,clock,float(tick));
        }
        if(change!=flex.revision)++revision;
        if(mower.equipped&&!mower.primed)mower.pose=mower.locate(bed,eye,0);
    }
};
}
