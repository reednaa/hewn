#pragma once
#include "Shaping.hpp"
#include "Kerf.hpp"
#include "PlantSweep.hpp"
#include "StoneContact.hpp"
#include "VertexRuns.hpp"
#if __APPLE__
#include <dispatch/dispatch.h>
#endif

namespace sw {

// A chip is a connected set of excised wood cells. Its shape, identity and
// mass never change during flight, settlement or a terrain edit.
struct WoodChip {
    Mesh shape;
    shaping::Frame pose{};
    uint64_t origin=0;
    uint32_t uid=0;
    std::vector<int> atoms;
    int milligrams=0;
    Artifact::Composition matter;
    uint32_t cellSeed=0;
    V3 cellOrigin{};
    V3 velocity{},omega{};
    float age=0;
    bool settled=false;
    bool foliage=false,crushed=false,mineral=false;
};

struct WoodDebris {
    std::vector<WoodChip> chips;
    Mesh landed;
    size_t natural=0;
    // The initial leaf litter uses the same support as a falling leaf.
    // Rebuild once after every rock has been generated.
    template<class W>void groundLitter(const W& w){
        natural=chips.size();
        if(!natural)return;
        for(auto& c:chips){
            V3 p=c.pose.origin;
            float d=.034f;
            auto y=[&](V3 q){return woodSupport(w,q.x,q.z);};
            V3 n=unit(V3{y(p-X*d)-y(p+X*d),2*d,y(p-Z*d)-y(p+Z*d)});
            c.pose=shaping::along(p,unit(n+Y*.24f));
            float delta=-INFINITY;
            for(auto& v:c.shape.v){
                V3 q=c.pose.point(shaping::xyz(v));
                delta=std::max(delta,y(q)-q.y);
            }
            c.pose.origin.y+=delta+.00012f;
        }
        rebuild();
    }
    // Change the generation only if an existing vertex can have moved.
    // Between rebuilds landed geometry only ever grows at its tail.
    int revision=0,generation=0;

    void launch(WoodChip&& chip) {
        size_t id=chips.size();
        chips.push_back(std::move(chip));
        prepare(id);
        if (chips.back().settled) ++revision;
    }
    size_t active() const {return flying.size();}
    void rebuild() {
        ++generation;
        landed.v.clear();
        flying.clear();
        cache.clear();
        corners.clear();
        patchTail.clear();
        cache.reserve(chips.size());
        for (size_t i=0;i<chips.size();i++) prepare(i);
        ++revision;
    }
    template<class W>
    void tick(const W& world,float dt) {
        if (!(dt>0)||!std::isfinite(dt)) return;
        if (cache.size()!=chips.size()) rebuild();
        if constexpr (requires{world.bed.revision;}) {
            if (world.bed.revision!=lastBed) {
                if (lastBed>=0&&!landed.v.empty()) resettle(world);
                if constexpr (requires{world.bed.patches[0].revision;}) {
                    patchVersions.clear();
                    for (auto& patch:world.bed.patches) patchVersions.push_back(patch.revision);
                }
            }
            lastBed=world.bed.revision;
        }
        if (flying.empty()) return;
        int steps=std::clamp(int(ceilf(std::min(dt,.5f)*120.f-.0001f)),1,60);
        float h=std::min(dt,.5f)/steps;
        // A flight pass reads a frozen terrain surface. Each job owns
        // distinct chip states. Merge landings strictly in input order.
        constexpr size_t block=48;
        auto advanceBlock=[&](size_t job){
            size_t end=std::min(flying.size(),(job+1)*block);
            for(size_t i=job*block;i<end;i++){
                auto id=flying[i];
                auto& chip=chips[id];
                for(int k=0;k<steps&&!chip.settled;k++)advance(world,chip,cache[id],h);
            }
        };
        size_t jobs=(flying.size()+block-1)/block;
#if __APPLE__
        if(jobs>=4)dispatch_apply_f(jobs,DISPATCH_APPLY_AUTO,&advanceBlock,[](void* f,size_t index){
            (*static_cast<decltype(advanceBlock)*>(f))(index);
        });
        else
#endif
        for(size_t i=0;i<jobs;i++)advanceBlock(i);
        size_t next=0;
        for (auto id:flying) {
            auto& chip=chips[id];
            if (chip.settled) shaping::rigid(landed,chip.shape,chip.pose);
            else flying[next++]=id;
        }
        if (next!=flying.size()) {
            flying.resize(next);
            ++revision;
        }
    }
    // A newly opened rock face can remove support without any soil
    // revision. Recheck only fragments whose footprints overlap the scar.
    template<class W>
    void rockChanged(const W& w,V2 low,V2 high){
        if(cache.size()!=chips.size())rebuild();
        bool changed=false;
        for(size_t i=0;i<chips.size();i++){
            auto& c=chips[i];
            if(!c.settled)continue;
            auto& g=cache[i];
            V2 q=c.pose.point(g.center).xz;
            if(simd_any(q+g.radius<low)||simd_any(q-g.radius>high))continue;
            if(lift(w,c,g)<-.00015f){c.settled=false;changed=true;}
        }
        if(changed)refreshPoses();
    }
    // Only the triangles touched by the moving sole, edge or projectile
    // receive momentum. A kick wakes the same settled object in place.
    void brush(PlantSweep& sweep){
        if(chips.empty()||sweep.path.empty()||sweep.energy<=sweep.spent)return;
        if(cache.size()!=chips.size())rebuild();
        bool changed=false;
        for(size_t id=0;id<chips.size();id++){
            auto& c=chips[id];
            if(!c.settled||c.milligrams<=0)continue;
            auto& g=cache[id];
            auto center=c.pose.point(g.center);
            if(!sweep.near(center-g.radius,center+g.radius))continue;
            PlantSweep::Hit hit;
            auto point=[&](int i){return c.pose.point(shaping::xyz(c.shape.v[i]));};
            for(int j=0;j<int(c.shape.v.size());j+=3)
                sweep.triangle(point(j),point(j+1),point(j+2),hit);
            if(!hit.valid())continue;
            float kg=c.milligrams*1.e-6f;
            float speed=simd_length(hit.velocity);
            float work=std::min(.5f*kg*sq(speed),sweep.energy-sweep.spent);
            if(work<=kg*.012f)continue;
            V3 shove=up(hit.velocity.xz,std::max(.13f*speed,hit.velocity.y));
            float kick=std::min(c.foliage?.51f:.26f,.011f/(.011f+kg));
            float v=std::min({4.6f,kick*speed,sqrtf(work/kg)});
            if(v<.1f)continue;
            c.velocity=unit(shove+Y*speed*(c.foliage?.62f:.39f))*v;
            c.omega=cross(hit.point-center,c.velocity)/std::max(.000008f,sq(g.radius));
            if(simd_length_squared(c.omega)>sq(60.f))c.omega=unit(c.omega)*60.f;
            sweep.spent+=kg*v*v;
            c.age=0;c.settled=false;
            changed=true;
        }
        if(changed)refreshPoses();
    }
    void draw(Mesh& moving) const {
        appendPoses(moving,flying);
    }

private:
    void appendPoses(Mesh& mesh,const std::vector<size_t>& ids)const{
        if(ids.size()<64){
            for(auto id:ids)shaping::rigid(mesh,chips[id].shape,chips[id].pose);
            return;
        }
        appendRuns(mesh,ids.size(),[&](size_t i){return chips[ids[i]].shape.v.size();},
            [&](size_t i,Vertex* dst){
                const auto& c=chips[ids[i]];
                shaping::rigidVertices(dst,c.shape.v.data(),c.shape.v.size(),c.pose);
            });
    }
    struct Geometry {
        V3 center{},inverse{};
        float radius=0;
        size_t first=0,end=0;
        uint32_t tail=0,tailEnd=0;
    };
    std::vector<Geometry> cache;
    std::vector<V3> corners;
    // Keep the original impulse patch, including its repeated corners
    // beyond the first 32. Height and support extrema only need one copy.
    std::vector<uint32_t> patchTail;
    std::vector<size_t> flying;
    std::vector<int> patchVersions;
    int lastBed=-1;
    void prepare(size_t id) {
        auto& chip=chips[id];
        auto bounds=shaping::bounds(chip.shape);
        auto extent=bounds.size();
        // Diagonal box inertia per unit mass. A chip has no interacting
        // neighbour during this solve, so its mass cancels in the impulse.
        V3 square=extent*extent;
        V3 axis=V3{square.y+square.z,square.x+square.z,square.x+square.y};
        size_t first=corners.size();
        V3 center=chip.foliage?bounds.mid():kerf::center(chip.shape);
        if (!treeparts::finite(center)||simd_any(center<bounds.lo)||simd_any(center>bounds.hi))
            center=bounds.mid();
        float radius2=0;
        auto tail=uint32_t(patchTail.size());
        std::array<uint32_t,256> recent;
        for (auto& v:chip.shape.v) {
            V3 p=shaping::xyz(v)-center;
            // A connected chip usually repeats each grid corner in several
            // triangles. Only one copy is needed by the contact solver.
            size_t k=first;
            while (k<corners.size()&&k<first+32&&simd_any(corners[k]!=p)) ++k;
            if(k==first+32){
                if(patchTail.size()==tail)recent.fill(0);
                auto& slot=recent[shaping::pointHash(p)>>24];
                if(slot&&simd_all(corners[first+slot]==p)){
                    patchTail.push_back(slot);
                    continue;
                }
                slot=uint32_t(corners.size()-first);
                patchTail.push_back(slot);
            }else if(k!=corners.size()){
                continue;
            }
            corners.push_back(p);
            radius2=std::max(radius2,simd_length_squared(p));
        }
        cache.push_back({center,12.f/simd_max(axis,V3{1.e-9f,1.e-9f,1.e-9f}),
                         sqrtf(radius2),first,corners.size(),tail,uint32_t(patchTail.size())});
        if (chip.settled) shaping::rigid(landed,chip.shape,chip.pose);
        else flying.push_back(id);
    }
    static V3 local(const shaping::Frame& f,V3 v) {
        return {simd_dot(v,f.x),simd_dot(v,f.y),simd_dot(v,f.z)};
    }
    static void rotate(shaping::Frame& f,V3 speed,float dt) {
        float magnitude=simd_length(speed);
        if (magnitude<1.e-7f) return;
        V3 axis=speed/magnitude;
        float c=cosf(magnitude*dt),s=sinf(magnitude*dt);
        auto turn=[&](V3 p){return p*c+cross(axis,p)*s+axis*(simd_dot(axis,p)*(1-c));};
        f.x=unit(turn(f.x));
        f.z=unit(cross(f.x,turn(f.y)));
        f.y=cross(f.z,f.x);
    }
    template<class W>
    float lift(const W& w,const WoodChip& chip,const Geometry& m) const {
        float raise=-INFINITY;
        V3 center=chip.pose.point(m.center);
        for (size_t k=m.first;k<m.end;k++) {
            V3 p=center+chip.pose.direction(corners[k]);
            raise=std::max(raise,woodSupport(w,p.x,p.z)-p.y);
        }
        return raise;
    }
    template<class W>
    void resettle(const W& w) {
        bool changed=false;
        for (size_t i=0;i<chips.size();i++) {
            auto& chip=chips[i];
            if (!chip.settled) continue;
            V3 center=chip.pose.point(cache[i].center);
            if constexpr (requires{w.bed.x0;w.bed.x1;w.bed.z0;w.bed.z1;}) {
                auto& b=w.bed;
                float r=cache[i].radius;
                bool regional=false;
                if constexpr(requires{b.terrain;})regional=bool(b.terrain);
                if (!regional&&(center.x+r<b.x0||center.x-r>b.x1||center.z+r<b.z0||center.z-r>b.z1)) continue;
                if constexpr (requires{b.patches[0].revision;b.across;b.down;b.pitch;b.tile;}) {
                    // Only changed terrain tiles can disturb settled chips.
                    // Include neighbouring irregular cells along tile seams.
                    float span=b.pitch*b.tile;
                    auto column=[&](float x){return std::clamp(int((x-b.x0)/span),0,b.across-1);};
                    auto row=[&](float z){return std::clamp(int((z-b.z0)/span),0,b.down-1);};
                    r+=b.pitch*2;
                    bool touched=false;
                    for (int j=row(center.z-r);j<=row(center.z+r);j++)
                        for (int k=column(center.x-r);k<=column(center.x+r);k++) {
                            size_t slot=j*b.across+k;
                            if (slot>=patchVersions.size()||patchVersions[slot]!=b.patches[slot].revision)
                                touched=true;
                        }
                    if (!regional&&!touched) continue;
                }
            }
            float dy=lift(w,chip,cache[i]);
            if (dy<-.0015f) {chip.settled=false;changed=true;}
            else if (dy>.0015f) {chip.pose.origin.y+=dy;changed=true;}
        }
        if (changed) refreshPoses();
    }
    // A moved support can change the pose of a resting chip. Its material
    // corners, inertia and mass are unchanged and remain reusable.
    void refreshPoses(){
        ++revision;++generation;
        landed.v.clear();
        flying.clear();
        std::vector<size_t> resting;
        resting.reserve(chips.size());
        for(size_t i=0;i<chips.size();i++){
            auto& chip=chips[i];
            if(chip.settled)resting.push_back(i);
            else flying.push_back(i);
        }
        appendPoses(landed,resting);
    }
    template<class W>
    void advance(const W& w,WoodChip& c,const Geometry& m,float dt) const {
        c.age+=dt;
        auto& f=c.pose;
        if(c.foliage){
            // Integrate wind pressure over both sides of the folded
            // sheet. A leaf falling edge-on offers less area. Unequal
            // pressure on the two halves also changes its angular speed.
            float mass=c.milligrams*1.e-6f;
            V3 p=f.point(m.center);
            float t=c.age;
            if constexpr(requires{w.meadow.clock;})t=w.meadow.clock;
            V3 wind=plantWind(p,t,p.y-w.ground(p.x,p.z)-m.radius);
            V3 flow=local(f,wind-c.velocity),spin=local(f,c.omega);
            V3 force{},moment{};
            for(size_t j=0;j<c.shape.v.size();j+=3){
                auto* v=c.shape.v.data()+j;
                V3 a=shaping::xyz(v[0])-m.center,b=shaping::xyz(v[1])-m.center,
                   d=shaping::xyz(v[2])-m.center;
                V3 n=cross(b-a,d-a);
                float twice=simd_length(n);
                if(twice<=1.e-10f)continue;
                n/=twice;
                V3 lever=(a+b+d)/3.f;
                V3 vel=flow-cross(spin,lever);
                float speed=simd_dot(n,vel);
                V3 load=(n*(speed*fabsf(speed))+.052f*vel*simd_length(vel))*(.30625f*twice);
                force+=load;
                moment+=cross(lever,load);
            }
            V3 dv=force*(dt/mass),dw=moment*m.inverse*(dt/mass);
            float limit=std::max(.015f,simd_length(flow)+m.radius*simd_length(spin));
            float rate=std::max(simd_length(dv),simd_length(dw)*m.radius);
            float fraction=limit/(limit+rate);
            c.velocity+=f.direction(dv)*fraction;
            c.omega=(c.omega+f.direction(dw)*fraction)*expf(-dt*2.34f);
        }
        V3 center=f.point(m.center)+(c.velocity-Y*(4.905f*dt))*dt;
        c.velocity-=Y*(9.81f*dt);
        rotate(f,c.omega,dt);
        f.origin=center-f.direction(m.center);

        bool stone=nearStone(w,center,m.radius+.001f);
        if (!stone&&center.y-w.ground(center.x,center.z)>1.8f*m.radius+.001f) return;
        float d=std::clamp(m.radius,.009f,.052f);
        float dx=w.ground(center.x-d,center.z)-w.ground(center.x+d,center.z);
        float dz=w.ground(center.x,center.z-d)-w.ground(center.x,center.z+d);
        V3 n=unit(V3{dx,2*d,dz});
        V3 direction=local(f,n);
        float least=INFINITY;
        V3 contact{};
        float depth=-INFINITY;
        if (stone) {
            // A chip can straddle two stone faces or hit one side before
            // its centre clears the edge. Use the actual contacting corner.
            V3 soil=n;
            for (size_t k=m.first;k<m.end;k++) {
                V3 p=center+f.direction(corners[k]),face=soil;
                float y=woodSupport(w,p.x,p.z,&face);
                float overlap=(y-p.y)*face.y;
                if (overlap>depth) {depth=overlap;contact=corners[k];n=face;}
            }
            if (depth<-.0001f) return;
            direction=local(f,n);
            least=simd_dot(direction,contact);
            f.origin+=n*depth;
        } else {
            for (size_t k=m.first;k<m.end;k++) {
                V3 q=corners[k];
                float h=simd_dot(direction,q);
                if (h<least) {least=h;contact=q;}
            }
            V3 p=center+f.direction(contact);
            depth=w.ground(p.x,p.z)-p.y;
            if (depth<-.0001f) return;
            f.origin.y+=depth;
        }
        V3 arm=f.direction(contact);

        // Distribute the impulse over the contacting face as it rolls flat.
        // Solving a single corner forever would drive a spurious spin.
        V3 patch[8]={arm};
        int count=1;
        float skin=std::min(m.radius*.53f,depth+.00032f);
        // Keep the most widely separated supporting corner even on a
        // long splinter with many coplanar samples at one end. Taking
        // the first eight in mesh order can sustain a false rocking mode.
        float spread=0;
        auto addCorner=[&](V3 q){
            if (simd_all(q==contact)||simd_dot(q,direction)>least+skin) return;
            float distance=simd_length_squared(q-contact);
            if(count<8)patch[count++]=f.direction(q);
            else if(distance>spread)patch[7]=f.direction(q);
            spread=std::max(spread,distance);
        };
        for(size_t k=m.first;k<std::min(m.end,m.first+32);k++)addCorner(corners[k]);
        for(size_t k=m.tail;k<m.tailEnd;k++)addCorner(corners[m.first+patchTail[k]]);
        auto inv=[&](V3 t){return f.direction(local(f,t)*m.inverse);};
        auto effective=[&](V3 axis){
            auto lever=cross(arm,axis);
            return 1.f+simd_dot(lever,inv(lever));
        };
        auto apply=[&](V3 j){c.velocity+=j;c.omega+=inv(cross(arm,j));};
        float total=0;
        for (int pass=0;pass<(count>1?3:1);pass++) for (int i=0;i<count;i++) {
            arm=patch[i];
            float strike=simd_dot(n,c.velocity+cross(c.omega,arm));
            if (strike>=0) continue;
            float restitution=!pass&&strike<-.49f?.23f:0.f;
            float j=-(1+restitution)*strike/effective(n);
            total+=j;
            apply(n*j);
            V3 tangent=c.velocity+cross(c.omega,arm);
            tangent-=n*simd_dot(tangent,n);
            float speed=simd_length(tangent);
            if (speed>1.e-7f) {
                V3 right=tangent/speed;
                apply(-right*std::min(.76f*j,speed/effective(right)));
            }
        }
        float roll=m.radius*simd_length(c.omega);
        c.omega*=std::max(0.f,1.f-.57f*total/(roll+.001f));
        float energy=simd_length_squared(c.velocity)+sq(m.radius)*simd_length_squared(c.omega);
        if (energy<.011f&&n.y>.64f) {
            f.origin.y+=lift(w,c,m);
            c.velocity=c.omega={};
            c.settled=true;
        }
    }
};
}
