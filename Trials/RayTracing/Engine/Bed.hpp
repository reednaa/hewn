#pragma once
#include "Matter.hpp"
#include "Landscape.hpp"
#include "Tessellation.hpp"
#include <unordered_map>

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
    std::vector<Rim> rims;
    std::vector<Column> cells;
    // Offset and depth removed, for plants and embedded stones on this cell.
    std::vector<V2> supports;
    std::array<Patch,across*down> patches{};
    std::vector<int> active;
    std::vector<uint8_t> queued;
    int revision=0;
    void create(const Landscape& world,BedStyle method){
        style=method;
        cells.resize(count);
        supports.assign(count,V2{0,0});
        rims.reserve(count*(style==BedStyle::Voronoi?6:4));
        queued.assign(count,0);
        for(int j=0;j<rows;j++)for(int i=0;i<cols;i++){
            Column& cell=cells[index(i,j)];
            Polygon poly=make(i,j);
            V2 s=centre(i,j);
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
            cell.relief=random2(i,j,17)-.5f;
            cell.base=world.height(s.x,s.y)+cell.relief*.009f;
            cell.fixed=i<2||j<2||i>=cols-2||j>=rows-2;
            cell.moisture=smooth(1.16f,-.11f,cell.base+noise(s.x,s.y)*.18f);
            bool sandy=world.scene==0&&(cell.base<1.34f||fabsf(s.x-world.path(s.y))<1.06f);
            cell.skin=sandy?Sand:Loam;
            if(noise(s.x*2.8f,s.y*2.2f)>.61f&&random2(i,j,804)>.81f)cell.skin=Gravel;
            cell.color=world.tint(s.x,s.y,cell.base);
            if(cell.skin==Gravel)cell.color=mixColor(cell.color,0x835d42,.52f);
            float variation=noise(s.x*1.7f,s.y*1.7f);
            cell.top=cell.units(.048f+variation*.132f);
            cell.subsoil=cell.units(.95f);
            cell.initial=cell.volume();
        }
        if(style==BedStyle::Joined)makeJunctions();
        updateMeshes();
    }
    void makeJunctions(){
        std::unordered_map<uint64_t,int> index;
        index.reserve(count*2);
        joints.reserve(count*2);
        for(int id=0;id<count;id++){
            const auto& c=cells[id];
            for(int k=0;k<c.count;k++){
                Rim& a=rims[c.start+k];
                const Rim& b=rims[c.start+(k+1)%c.count];
                const Rim& prev=rims[c.start+(k+c.count-1)%c.count];
                if(a.other<0||b.other<0)continue;
                std::array<int,3> ids={id,a.other,b.other};
                std::sort(ids.begin(),ids.end());
                uint64_t key=uint64_t(ids[0])<<40|uint64_t(ids[1])<<20|uint64_t(ids[2]);
                auto [it,insert]=index.emplace(key,int(joints.size()));
                if(insert)joints.emplace_back();
                a.joint=it->second;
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
    int at(V2 p)const{
        if(!inside(p))return -1;
        int i=std::min(int((p.x-x0)*perMetre),cols-1),j=std::min(int((p.y-z0)*perMetre),rows-1);
        int best=index(i,j);
        if(style<BedStyle::Voronoi)return best;
        float closest=simd_length_squared(cells[best].site-p);
        for(int y=std::max(j-2,0);y<=std::min(j+2,rows-1);y++)
            for(int x=std::max(i-2,0);x<=std::min(i+2,cols-1);x++){
                int me=index(x,y);
                float d=simd_length_squared(cells[me].site-p);
                if(d<closest){best=me;closest=d;}
            }
        return best;
    }
    // Rendering and ray contact share the same cap triangles.
    float rimHeight(const Column& cell,const Rim& rim)const{
        if(style==BedStyle::Steps)return cell.elevation();
        if(style==BedStyle::Voronoi)return rim.y+cell.offset();
        if(style==BedStyle::Joined){
            if(rim.joint<0)return rim.y+cell.offset();
            const auto& j=joints[rim.joint];
            return rim.y+blend(cell.offset(),j.shift,j.share);
        }
        int i=int((rim.p.x-x0)*perMetre+.5f),j=int((rim.p.y-z0)*perMetre+.5f);
        if(i==0||i==cols||j==0||j==rows)return rim.y;
        int a=i+j*cols;
        return rim.y+(cells[a].offset()+cells[a-1].offset()+cells[a-cols].offset()+cells[a-cols-1].offset())*.25f;
    }
    float sample(int id,V2 p)const{
        const Column& cell=cells[id];
        float h=cell.elevation();
        if(style==BedStyle::Steps)return h;
        V2 q=p-cell.site;
        const Rim *a=&rims[cell.start+cell.count-1];
        for(int j=cell.start;j<cell.start+cell.count;j++){
            const Rim& b=rims[j];
            V2 v=a->p-cell.site,w=b.p-cell.site;
            float den=cross2(v,w);
            if(den<-.000000001f){
                float u0=cross2(q,w)/den,u1=cross2(v,q)/den;
                if(std::min(u0,u1)>=-.0001f)
                    return h+u0*(rimHeight(cell,*a)-h)+u1*(rimHeight(cell,b)-h);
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
    void updateMeshes(){
        bool changed=false;
        for(int n=0;n<int(patches.size());n++){
            auto& p=patches[n];
            if(!p.dirty)continue;
            int x=n%across*tile,y=n/across*tile;
            p.mesh.v.clear();
            p.mesh.v.reserve(tile*tile*20);
            for(int j=y;j<y+tile;j++)for(int i=x;i<x+tile;i++)addCell(p.mesh,index(i,j));
            p.dirty=false;p.revision++;
            changed=true;
        }
        revision+=changed;
    }
    void wake(int id){
        if(id<0||queued[id]||cells[id].fixed)return;
        queued[id]=1;
        active.push_back(id);
    }
    void touch(int id){
        int x=id%cols,y=id/cols;
        patches[block(x,y)].dirty=true;
        wake(id);
        const Column& cell=cells[id];
        supports[id]=V2{std::min(0.f,cell.offset()),cell.metres(cell.initial-cell.subsoil-cell.top)};
        if(style==BedStyle::Joined)refreshJunctions(cell);
        for(int j=cell.start;j<cell.start+cell.count;j++){
            int n=rims[j].other;
            if(n<0)continue;
            patches[block(n%cols,n/cols)].dirty=true;
            wake(n);
        }
        if(style==BedStyle::Shared)
            for(int dx:{-1,1})for(int dy:{-1,1})
                if(index(x+dx,y+dy)>=0)patches[block(x+dx,y+dy)].dirty=true;
    }
    template<class F>
    void nearby(V2 point,float radius,F visit){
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
        std::vector<int> current;
        current.swap(active);
        active.reserve(current.size()+8);
        for(int id:current)queued[id]=0;
        for(int id:current){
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
    Mix inventory()const{
        Mix result;
        for(auto& cell:cells)result+=cell.inventory();
        return result;
    }
};
}
