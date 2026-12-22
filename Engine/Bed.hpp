#pragma once
#include "Matter.hpp"
#include "Landscape.hpp"
#include "Tessellation.hpp"
#include <thread>
#include <deque>
#include <unordered_map>
#include <set>

namespace sw {
struct Bed:Layout {
    struct Patch {
        Mesh mesh;
        bool dirty=true;
        int revision=0;
    };
    // A junction is the point where three Voronoi caps meet. Each cap votes
    // with the area of the two incident triangles. Moving all three corners
    // toward that mean preserves the volume integral over the patch.
    struct Junction {
        int ids[3]{};
        float weights[3]{};
        int n=0;
        float share=0, shift=0;
    };
    std::vector<Junction> joints;
    mutable std::vector<Rim> rims;
    // Stable references while a neighbouring interval is activated during settling.
    mutable std::deque<Column> cells;
    // Immutable XZ addresses stay hot without pulling nine columns of
    // inventory and provenance into the cache for every contact query.
    std::vector<V2> sites;
    // Offset and depth removed, for plants and embedded stones on this cell.
    mutable std::vector<V2> supports;
    std::array<Patch,across*down> patches{};
    std::vector<int> active,processing;
    mutable std::vector<uint8_t> queued;
    int revision=0;
    // An untouched cell is implicit. Its integer site is permanent. Dense
    // indices are local handles only and are never serialized in a seeded world.
    std::shared_ptr<const WorldGenerator> terrain;
    mutable std::unordered_map<int,int> addresses;
    std::set<int> modified;
    std::vector<int> changes;
    static constexpr int wide=WorldSpec::columns/tile;
    std::vector<int> stamps;
    void open(std::shared_ptr<const WorldGenerator> g){
        terrain=std::move(g);revision=1;
        addresses.reserve(65536);
        stamps.resize(wide*wide);
    }
    bool contains(V2 p)const{return terrain?WorldSpec::inside(p):inside(p);}
    static int patchOf(int source){
        return (source%WorldSpec::columns)/tile+(source/WorldSpec::columns)/tile*wide;
    }
    static int adjacent(int source,int edge){
        int i=WorldSpec::x(source),j=WorldSpec::z(source);
        int side=(j&1)?1:-1;
        static constexpr int dx[]={-1,0,0,1,0,0},dz[]={0,1,1,0,-1,-1};
        i+=dx[edge]+((side>0?(edge==2||edge==4):(edge==1||edge==5))?side:0);
        j+=dz[edge];
        if(i< -WorldSpec::columns/2||j< -WorldSpec::columns/2||
           i>=WorldSpec::columns/2||j>=WorldSpec::columns/2)return -1;
        return WorldSpec::key(i,j);
    }
    int activate(int source)const{
        if(source<0)return -1;
        auto [it,added]=addresses.try_emplace(source,int(cells.size()));
        if(!added)return it->second;
        int id=it->second;
        auto& c=cells.emplace_back();
        c.site=WorldSpec::centre(source);
        c.base=terrain->height(c.site);c.area=pitch*pitch;c.source=source;
        c.moisture=terrain->moisture(c.site,c.base);
        c.skin=c.base<terrain->level(c.site)+.55f?Sand:Loam;
        if(terrain->stratum(c.site,c.base)>.8f)c.skin=Gravel;
        c.color=terrain->tint(c.site,c.base);
        c.top=c.units(.052f+.137f*terrain->field(c.site*.52f,65));
        c.subsoil=c.units(.95f);c.initial=c.volume();
        c.count=6;c.start=int(rims.size());
        int x=WorldSpec::x(source),z=WorldSpec::z(source);
        voronoi::Footprint f(z);
        for(int k=0;k<6;k++){
            V2 p=(V2{float(x),float(z)}+f.rim[k])*pitch;
            rims.push_back({p,terrain->height(p),-1});
        }
        supports.push_back({});queued.push_back(0);
        return id;
    }
    // Connect only the patch undergoing work, including its one-ring halo.
    void connect(int id){
        auto& c=cells[id];
        for(int k=0;k<6;k++){
            int slot=c.start+(k+1)%6;
            if(rims[slot].other<0){
                int other=activate(adjacent(c.source,k));
                rims[slot].other=other;
            }
        }
    }
    float offsetAt(int source)const{
        auto i=addresses.find(source);
        return i==addresses.end()?0.f:cells[i->second].offset();
    }
    float ground(V2 p)const{
        if(!terrain)return sample(at(p),p);
        if(!WorldSpec::inside(p))return terrain->height(p);
        int source=WorldSpec::siteAt(p);
        auto found=addresses.find(source);
        if(found!=addresses.end())return sample(found->second,p);
        // Same fan as an active cap, evaluated without materialising it.
        int i=WorldSpec::x(source),j=WorldSpec::z(source);
        V2 center=WorldSpec::centre(source),q=p-center;
        float h=terrain->height(center);
        voronoi::Footprint f(j);
        V2 a=(V2{float(i),float(j)}+f.rim[5])*pitch;
        for(auto v:f.rim){
            V2 b=(V2{float(i),float(j)}+v)*pitch;
            float det=cross2(a-center,b-center),u=cross2(q,b-center),w=cross2(a-center,q);
            if(std::max(u,w)<=-.00011f*det&&std::min(u/det,w/det)>=-.0001f)
                return h+u/det*(terrain->height(a)-h)+w/det*(terrain->height(b)-h);
            a=b;
        }
        return h;
    }
    // Static row assignment and deterministic concatenation keep material
    // addresses and polygon order independent of thread scheduling.
    template<class F> static void parallel(int size,F task){
        int n=std::min(6,std::max(1,int(std::thread::hardware_concurrency())-1));
        std::vector<std::thread> jobs;
        for(int k=1;k<n;k++)jobs.emplace_back(task,k,size*k/n,size*(k+1)/n);
        task(0,0,size/n);
        for(auto& job:jobs)job.join();
    }
    void create(const Landscape& world,BedStyle method,TerrainCaps* source=nullptr){
        style=method;
        cells.resize(count);
        if(style<BedStyle::Voronoi)sites.clear();
        else if(source&&source->centres()){
            const auto* input=source->centres();
            sites.assign(input,input+count);
        }else{
            sites.resize(count);
            for(int id=0;id<count;++id)sites[id]=centre(id%cols,id/cols);
        }
        supports.assign(count,V2{0,0});
        queued.assign(count,0);
        const auto* caps=source&&!sites.empty()?source->finish():nullptr;
        std::array<std::vector<Rim>,6> bands;
        std::array<int,6> base{};
        parallel(rows,[&](int lane,int begin,int end){
          auto& rims=bands[lane];
          rims.reserve(size_t(end-begin)*cols*(style>=BedStyle::Voronoi?6:4)+256);
          for(int j=begin;j<end;j++)for(int i=0;i<cols;i++){
            Column& cell=cells[index(i,j)];
            cell.source=uint32_t(index(i,j));
            Polygon poly;
            if(caps&&caps[cell.source].count>=3&&caps[cell.source].count<=12){
                const auto& cap=caps[cell.source];
                for(uint32_t k=0;k<cap.count;k++)poly.add(cap.p[k],cap.other[k]);
            }else poly=make(i,j,sites.data());
            V2 s=sites.empty()?centre(i,j):sites[cell.source];
            cell.site=s;
            cell.start=int(rims.size());
            cell.count=poly.count;
            float area=0;
            V2 a=poly.points[poly.count-1].p;
            for(int k=0;k<poly.count;k++){
                auto [b,other]=poly.points[k];
                area+=.5f*cross2(b-s,a-s);
                float y=world.height(b.x,b.y);
                if(b.x<=x0+.00001f||b.x>=x1-.00001f){
                    float t=floorf(4*b.y)*.25f;
                    y=blend(world.height(b.x,t),world.height(b.x,t+.25f),4*(b.y-t));
                }
                if(b.y<=z0+.00001f||b.y>=z1-.00001f){
                    float t=floorf(4*b.x)*.25f;
                    y=blend(world.height(t,b.y),world.height(t+.25f,b.y),4*(b.x-t));
                }
                rims.push_back({b,y,other});
                a=b;
            }
            assert(area>1e-7f);
            cell.area=area;
            cell.relief=random2(i-seedX,j-seedZ,17)-.5f;
            cell.base=world.height(s.x,s.y)+cell.relief*.009f;
            cell.fixed=i<2||j<2||i>=cols-2||j>=rows-2;
            cell.moisture=smooth(1.16f,-.11f,cell.base+noise(s.x,s.y)*.18f);
            bool sandy=world.scene==0&&(cell.base<1.34f||fabsf(s.x-world.path(s.y))<1.06f);
            cell.skin=sandy?Sand:Loam;
            if(noise(s.x*2.8f,s.y*2.2f)>.61f&&random2(i-seedX,j-seedZ,804)>.81f)cell.skin=Gravel;
            cell.color=world.tint(s.x,s.y,cell.base);
            if(cell.skin==Gravel)cell.color=mixColor(cell.color,0x835d42,.52f);
            float variation=noise(s.x*1.7f,s.y*1.7f);
            cell.top=cell.units(.048f+variation*.132f);
            cell.subsoil=cell.units(.95f);
            cell.initial=cell.volume();
          }
        });
        if(source)source->discard();
        size_t total=0;
        for(size_t i=0;i<bands.size();i++){base[i]=int(total);total+=bands[i].size();}
        rims.resize(total);
        parallel(rows,[&](int lane,int begin,int end){
            auto& band=bands[lane];
            std::copy(band.begin(),band.end(),rims.begin()+base[lane]);
            std::vector<Rim>().swap(band);
            for(int k=begin*cols;k<end*cols;k++)cells[k].start+=base[lane];
        });
        if(style==BedStyle::Joined)makeJunctions();
        parallel(int(patches.size()),[&](int,int first,int end){
            for(int k=first;k<end;k++)refreshPatch(k);
        });
        ++revision;
    }
    void makeJunctions(){
        // The smallest-numbered cap owns this corner. Looking through
        // its short rim avoids a world-sized hash table of junction keys.
        joints.reserve(count*2);
        for(int id=0;id<count;id++){
            const auto& c=cells[id];
            for(int k=0;k<c.count;k++){
                Rim& a=rims[c.start+k];
                const Rim& b=rims[c.start+(k+1)%c.count];
                const Rim& prev=rims[c.start+(k+c.count-1)%c.count];
                if(a.other<0||b.other<0)continue;
                int owner=std::min({id,a.other,b.other});
                if(owner!=id){
                    auto& parent=cells[owner];
                    int other=a.other==owner?b.other:a.other;
                    for(int u=0;u<parent.count;u++){
                        auto& left=rims[parent.start+u];
                        int right=rims[parent.start+(u+1)%parent.count].other;
                        if((left.other==id&&right==other)||(right==id&&left.other==other)){
                            a.joint=left.joint;
                            break;
                        }
                    }
                }
                if(a.joint<0){
                    a.joint=int(joints.size());
                    joints.emplace_back();
                }
                auto& v=joints[a.joint];
                assert(v.n<3);
                v.ids[v.n]=id;
                v.weights[v.n]=fabsf(cross2(a.p-c.site,b.p-prev.p));
                v.n++;
            }
        }
    }
    void refreshJunctions(const Column& cell){
        for(int k=cell.start;k<cell.start+cell.count;k++){
            int which=rims[k].joint;
            if(which<0)continue;
            auto& j=joints[which];
            float lo=1e6f,hi=-1e6f,sum=0,weight=0;
            for(int i=0;i<j.n;i++){
                float v=cells[j.ids[i]].offset();
                sum+=v*j.weights[i];weight+=j.weights[i];
                lo=std::min(lo,v);hi=std::max(hi,v);
            }
            j.share=smooth(.123f,.039f,hi-lo);
            j.shift=weight>0?sum/weight:0.f;
        }
    }
    // Two packed pairs of (x,z) deltas give four squared distances. FADDP
    // matches the multiply then horizontal add of simd_length_squared,
    // including the rounding at a Voronoi boundary.
    static V4 distances(V4 a,V4 b){
        a*=a;b*=b;
#if defined(__APPLE__) && defined(__aarch64__)
        V4 result;
        __asm__("faddp.4s %0, %1, %2" : "=w"(result) : "w"(a),"w"(b));
        return result;
#else
        return {a.x+a.y,a.z+a.w,b.x+b.y,b.z+b.w};
#endif
    }
    int at(V2 p)const{
        if(terrain)return contains(p)?activate(WorldSpec::siteAt(p)):-1;
        if(!inside(p))return -1;
        int i=std::min(int((p.x-x0)*perMetre),cols-1),j=std::min(int((p.y-z0)*perMetre),rows-1);
        int best=index(i,j);
        if(style<BedStyle::Voronoi)return best;
        float closest=simd_length_squared(sites[best]-p);
        if(i>0&&i+1<cols&&j>0&&j+1<rows){
            const V2* s=sites.data()+best;
            auto pair=[&](int left,int right){
                V2 a=s[left],b=s[right];
                return V4{a.x,a.y,b.x,b.y}-p.xyxy;
            };
            V4 top=distances(pair(-cols-1,-cols),pair(1-cols,-1));
            V4 bottom=distances(pair(1,cols-1),pair(cols,cols+1));
            float nearest=simd_reduce_min(simd_min(top,bottom));
            // The original search prefers the centre, then row order.
            if(nearest<closest){
                auto a=simd_int4{0,1,2,3}|((top!=nearest)&8);
                auto b=simd_int4{4,5,6,7}|((bottom!=nearest)&8);
                constexpr int offsets[]{-cols-1,-cols,1-cols,-1,1,cols-1,cols,cols+1};
                best+=offsets[simd_reduce_min(simd_min(a,b))];
                closest=nearest;
            }
            if(closest<pitch*pitch)return best;
        }
        // Sites stay in the inner 82% of each square. Beyond the first
        // ring a site is at least 1.09 pitches away. At the very edge of
        // the domain a point can still be closer to a second-ring site.
        auto visit=[&](int r){
            for(int y=std::max(j-r,0);y<=std::min(j+r,rows-1);y++)
                for(int x=std::max(i-r,0);x<=std::min(i+r,cols-1);x++){
                    int me=x+y*cols;
                    float d=simd_length_squared(sites[me]-p);
                    if(d<closest){best=me;closest=d;}
                }
        };
        visit(1);
        if(closest>=pitch*pitch)visit(2);
        return best;
    }
    // Rendering and ray contact share the same cap triangles.
    float rimHeight(const Column& cell,const Rim& rim,float delta)const{
        if(style==BedStyle::Steps)return cell.base+delta;
        if(style==BedStyle::Voronoi)return rim.y+delta;
        if(style==BedStyle::Joined){
            if(rim.joint<0)return rim.y+delta;
            const auto& j=joints[rim.joint];
            return rim.y+blend(delta,j.shift,j.share);
        }
        int i=int((rim.p.x-x0)*perMetre+.5f),j=int((rim.p.y-z0)*perMetre+.5f);
        if(i==0||i==cols||j==0||j==rows)return rim.y;
        int a=i+j*cols;
        return rim.y+(cells[a].offset()+cells[a-1].offset()+cells[a-cols].offset()+cells[a-cols-1].offset())*.25f;
    }
    float rimHeight(const Column& cell,const Rim& rim)const{return rimHeight(cell,rim,cell.offset());}
    float sample(int id,V2 p)const{
        const Column& cell=cells[id];
        float delta=cell.volume()==cell.initial?0.f:cell.offset(),h=cell.base+delta;
        if(style==BedStyle::Steps)return h;
        V2 q=p-cell.site;
        const Rim *a=&rims[cell.start+cell.count-1];
        for(int j=cell.start;j<cell.start+cell.count;j++){
            const Rim& b=rims[j];
            V2 v=a->p-cell.site,w=b.p-cell.site;
            float den=cross2(v,w);
            float left=cross2(q,w),right=cross2(v,q);
            // The winding gives a negative denominator. Reject clear
            // misses before division, then apply the exact edge tolerance.
            if(den<-.000000001f&&std::max(left,right)<=-.00011f*den){
                float u0=left/den,u1=right/den;
                if(std::min(u0,u1)>=-.0001f)
                    return h+u0*(rimHeight(cell,*a,delta)-h)+u1*(rimHeight(cell,b,delta)-h);
            }
            a=&b;
        }
        return h;
    }
    void addCell(Mesh& mesh,int id)const{
        const Column& cell=cells[id];
        C c=cell.albedo();
        uint32_t surface=Earth|((cell.cover()+1)<<8);
        V3 center=up(cell.site,cell.elevation());
        const Rim *a=&rims[cell.start+cell.count-1];
        V3 left=up(a->p,rimHeight(cell,*a));
        for(int j=cell.start;j<cell.start+cell.count;j++){
            const Rim& b=rims[j];
            V3 right=up(b.p,rimHeight(cell,b));
            mesh.tri(center,left,right,c,surface);
            if(style!=BedStyle::Shared){
                V3 lo=left,ro=right;
                if(b.other>=0){
                    const Column& other=cells[b.other];
                    float drop=style==BedStyle::Steps?center.y-other.elevation():cell.offset()-other.offset();
                    if(style==BedStyle::Joined){
                        lo.y-=drop*(a->joint<0?1.f:1.f-joints[a->joint].share);
                        ro.y-=drop*(b.joint<0?1.f:1.f-joints[b.joint].share);
                    }else{
                        lo.y-=drop;ro.y-=drop;
                    }
                }else{
                    lo.y=a->y; ro.y=b.y;
                }
                if(left.y>lo.y+.00001f||right.y>ro.y+.00001f||b.other<0){
                    C side=mixColor(fresh[Clay],c,.68f);
                    mesh.quad(left,lo,ro,right,shade(side,.92f),surface);
                }
            }
            a=&b;left=right;
        }
    }
    void refreshPatch(int n){
        auto& p=patches[n];
        int x=n%across*tile,y=n/across*tile;
        p.mesh.v.clear();
        p.mesh.v.reserve(tile*tile*20);
        for(int j=y;j<y+tile;j++)for(int i=x;i<x+tile;i++)addCell(p.mesh,index(i,j));
        p.dirty=false;p.revision++;
    }
    std::vector<int> pending;
    void mark(int patch){
        if(!patches[patch].dirty)pending.push_back(patch);
        patches[patch].dirty=true;
    }
    void updateMeshes(){
        if(terrain){if(!pending.empty()){++revision;pending.clear();}return;}
        if(pending.empty())return;
        for(int n:pending)refreshPatch(n);
        pending.clear();
        ++revision;
    }
    void wake(int id){
        if(id<0||queued[id]||cells[id].fixed)return;
        queued[id]=1;
        active.push_back(id);
    }
    void touch(int id){
        if(terrain){
            connect(id);
            auto& c=cells[id];
            modified.insert(c.source);
            changes.push_back(c.source);
            supports[id]={std::min(0.f,c.offset()),c.metres(c.initial-c.top-c.subsoil)};
            auto dirty=[&](int n){
                if(n<0)return;
                int patch=patchOf(cells[n].source);
                if(stamps[patch]!=revision+1){stamps[patch]=revision+1;pending.push_back(patch);}
                wake(n);
            };
            dirty(id);
            for(int k=0;k<6;k++)dirty(rims[c.start+k].other);
            return;
        }
        int x=id%cols,y=id/cols;
        mark(block(x,y));
        wake(id);
        const Column& cell=cells[id];
        supports[id]=V2{std::min(0.f,cell.offset()),cell.metres(cell.initial-cell.subsoil-cell.top)};
        if(style==BedStyle::Joined)refreshJunctions(cell);
        for(int j=cell.start;j<cell.start+cell.count;j++){
            int n=rims[j].other;
            if(n<0)continue;
            mark(block(n%cols,n/cols));
            wake(n);
        }
        if(style==BedStyle::Shared)
            for(int dx:{-1,1})for(int dy:{-1,1})
                if(index(x+dx,y+dy)>=0)mark(block(x+dx,y+dy));
    }
    template<class F>
    void nearby(V2 point,float radius,F visit)const{
        if(terrain){
            int x=int(floorf(point.x*perMetre)),z=int(floorf(point.y*perMetre));
            int s=2+int(radius*perMetre),lim=WorldSpec::columns/2;
            for(int j=std::max(z-s,-lim);j<=std::min(z+s,lim-1);j++)
                for(int i=std::max(x-s,-lim);i<=std::min(x+s,lim-1);i++){
                    int id=activate(WorldSpec::key(i,j));
                    if(!cells[id].fixed)visit(id,cells[id]);
                }
            return;
        }
        int x=int((point.x-x0)*perMetre),y=int((point.y-z0)*perMetre);
        int span=1+int(radius*perMetre);
        for(int j=std::max(0,y-span);j<=std::min(rows-1,y+span);j++)
            for(int i=std::max(0,x-span);i<=std::min(cols-1,x+span);i++){
                int id=index(i,j);
                if(!cells[id].fixed)visit(id,cells[id]);
            }
    }
    bool hit(V3 origin,V3 dir,V3& contact,float reach=2.65f)const{
        if(dir.y>-.12f)return false;
        float previous=0;
        for(float t=.18f;t<reach;t+=pitch*.39f){
            V3 p=origin+dir*t;
            int id=at(p.xz);
            if(id>=0&&sample(id,p.xz)>=p.y){
                if(cells[id].fixed)return false;
                float hi=t;
                for(int j=0;j<10;j++){
                    float mid=.5f*(previous+hi);
                    V3 q=origin+dir*mid;
                    int c=at(q.xz);
                    if(c<0||sample(c,q.xz)<q.y)previous=mid;
                    else hi=mid;
                }
                contact=origin+dir*hi;
                return true;
            }
            previous=t;
        }
        return false;
    }
    int receivingCell(V2 p)const{
        int id=at(p);
        if(id<0||!cells[id].fixed)return id;
        if(terrain){
            int best=-1;float dist=INFINITY;
            nearby(p,1.25f,[&](int n,const Column& c){
                float q=simd_distance_squared(c.site,p);
                if(q<dist){dist=q;best=n;}
            });
            return best;
        }
        // A clod that hits a protected root comes to rest at its nearest
        // free perimeter. Only material leaving the rectangle crosses out.
        int i=id%cols,j=id/cols,best=-1;
        float closest=1e8f;
        for(int r=1;r<=std::max(cols,rows);r++){
            for(int y=std::max(0,j-r);y<=std::min(rows-1,j+r);y++)
                for(int x=std::max(0,i-r);x<=std::min(cols-1,i+r);x++){
                    if(std::max(abs(x-i),abs(y-j))!=r)continue;
                    int k=index(x,y);
                    if(cells[k].fixed)continue;
                    float d=simd_length_squared(p-cells[k].site);
                    if(d<closest){closest=d;best=k;}
                }
            if(best>=0&&sq(pitch*(r-.5f))>closest)return best;
        }
        return best;
    }
    bool deposit(int id,const Mix& load){
        if(id<0||cells[id].fixed)return false;
        if(load.volume()>0){cells[id].loose+=load;touch(id);}
        return true;
    }
    void impact(V2 site,float radius,Mix load){
        // Approximate the contact disc at cell centres. Weight by footprint
        // area so a sliver of a Voronoi polygon cannot acquire an entire clod.
        struct Portion { int id;float weight; };
        std::array<Portion,64> contacts;
        float total=0;
        int n=0;
        int main=at(site);
        float support=std::min(pitch*2.48f,radius+pitch*1.28f);
        nearby(site,support,[&](int id,const Column& c){
            float overlap=1.f-simd_length_squared(site-c.site)/sq(support);
            if(overlap<=0.f||n>=int(contacts.size()))return;
            float w=c.area*overlap*overlap;
            contacts[n++]={id,w};
            total+=w;
        });
        for(int k=0;k<n;k++){
            auto [id,w]=contacts[k];
            Units part=k==n-1||total<=w?load.volume():llround(load.volume()*double(w)/total);
            deposit(id,load.take(part));
            total-=w;
        }
        if(load.volume()>0)deposit(main,load);
    }
    // Move only the exposed layer toward its steepest unstable neighbour.
    // The height change divides by both cell areas so unequal cells settle
    // without creating volume. Each affected neighbour wakes for the next tick.
    void settle(){
        if(active.empty())return;
        processing.clear();
        processing.swap(active);
        for(int id:processing)queued[id]=0;
        for(int id:processing){
            if(terrain)connect(id);
            Column& a=cells[id];
            float limit=a.repose(),loss=.0016f;
            int downhill=-1;
            for(int k=a.start;k<a.start+a.count;k++){
                int j=rims[k].other;
                if(j<0||cells[j].fixed)continue;
                const Column& b=cells[j];
                float diff=a.elevation()-b.elevation();
                float stable=std::max(a.base-b.base,limit*simd_distance(a.site,b.site));
                float excess=diff-stable;
                if(excess>loss){loss=excess;downhill=j;}
            }
            if(downhill<0)continue;
            Column& b=cells[downhill];
            float factor=a.loose.volume()? .65f : .29f;
            float volume=loss*factor/(1.f/a.area+1.f/b.area);
            Units amount=std::min(Units(volume*cubicMetre),a.units(a.loose.volume()?.086f:.019f));
            if(a.loose.volume())amount=std::min(amount,a.loose.volume());
            Mix debris=a.extract(amount);
            if(debris.volume()>0){
                b.loose+=debris;
                touch(id);
                touch(downhill);
            }
        }
    }
    // Verify that every removed interval still exists exactly once. A
    // duplicated clod of the same mass cannot cover up a missing original.
    bool conserved(const Mix& carried)const{
        if(!carried.accounted())return false;
        std::vector<Portion> parts=carried.portions;
        for(const auto& c:cells)if(!c.loose.portions.empty()||c.loose.volume()){
            if(!c.loose.accounted())return false;
            parts.insert(parts.end(),c.loose.portions.begin(),c.loose.portions.end());
        }
        std::sort(parts.begin(),parts.end(),[](const Portion& a,const Portion& b){
            if(a.source!=b.source)return a.source<b.source;
            if(a.kind!=b.kind)return a.kind<b.kind;
            return a.start<b.start;
        });
        size_t j=0;
        std::vector<const Column*> order;
        if(terrain)for(int source:modified)order.push_back(&cells[addresses.at(source)]);
        size_t n=0;
        while(n<(terrain?order.size():cells.size())){
            const auto& c=terrain?*order[n]:cells[n];++n;
            Units top=c.top,subsoil=c.subsoil;
            while(j<parts.size()&&parts[j].source==c.source){
                const auto& p=parts[j++];
                if(p.kind!=c.skin&&p.kind!=Clay)return false;
                Units& end=p.kind==Clay?subsoil:top;
                if(end!=p.start)return false;
                end+=p.count;
            }
            if(subsoil!=c.units(.95f)||top+subsoil!=c.initial)return false;
        }
        return j==parts.size();
    }
    Mix inventory()const{
        Mix result;
        for(auto& cell:cells)result+=cell.inventory();
        return result;
    }
};
}
