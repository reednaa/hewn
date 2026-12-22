#pragma once
#include "Bed.hpp"
#include <map>

namespace sw {
// Water is conserved as volume on a fixed horizontal control mesh. One
// signed discharge per shared edge, so neighbouring pages never both own it.
// Fine soil volumes alter the hydraulic grade. Solid intersections subdivide
// each flow path across its width and over its submerged height.
struct WaterSystem {
    static constexpr int n=WorldSpec::extent*2,count=n*n,lanes=8;
    static constexpr float pitch=.5f,area=pitch*pitch;
    static constexpr double tick=1./30;
    struct Cell {double depth=0;float bed=0,qx=0,qz=0;};
    struct Gate {float bottom,top;int member;};
    using Face=std::array<std::vector<Gate>,lanes>;
    std::vector<Cell> cells;
    std::vector<float> predicted,scale;
    std::vector<int> route;
    std::vector<uint8_t> boundary,wet;
    std::map<int,Face> rockGates,gates;
    std::vector<int> blocked;
    std::vector<uint8_t> inspected,projected;
    size_t mapped=0;
    int structure=-1,stone=-1;
    double remainder=0,initial=0,incoming=0,outgoing=0;
    float supply=0;
    int spring=-1,revision=0;
    std::vector<V2> surface;
    static V2 position(int id){return V2{float(id%n)+.5f,float(id/n)+.5f}*pitch-WorldSpec::half;}
    static int id(V2 p){
        if(!WorldSpec::inside(p))return -1;
        auto q=(p+WorldSpec::half)/pitch;
        return std::min(n-1,int(q.x))+n*std::min(n-1,int(q.y));
    }
    float head(int i)const{return cells[i].bed+float(cells[i].depth);}
    float height(V2 p)const{
        int i=id(p);
        return i>=0&&!cells.empty()&&cells[i].depth>.00001?head(i):-1000.f;
    }
    V2 current(V2 p)const{
        int i=id(p);
        if(i<0||cells.empty()||cells[i].depth<.002)return {};
        auto& c=cells[i];
        V2 q={c.qx+(i%n?cells[i-1].qx:0),c.qz+(i>=n?cells[i-n].qz:0)};
        V2 v=q*(.5f/std::max(.03f,float(c.depth)));
        return v*(4.f/std::max(4.f,simd_length(v)));
    }
    double volume()const{
        double v=0;
        for(auto& c:cells)v+=c.depth*area;
        return v;
    }
    bool conserved()const{return std::abs(volume()+outgoing-incoming-initial)<.000001*std::max(1.,initial);}
    void create(const WorldGenerator& g){
        cells.resize(count);boundary.resize(count);wet.resize(count);
        surface.resize(count);predicted.resize(count);scale.resize(count);
        blocked.resize(count*2);
        float high=-INFINITY,upstream=-INFINITY;
        int source=-1;
        for(int i=0;i<count;i++){
            auto p=position(i);
            auto& c=cells[i];c.bed=g.height(p);
            float h=g.level(p);
            c.depth=std::max(0.f,h-c.bed);
            bool rim=i%n==0||i%n==n-1||i<n||i>=count-n;
            if(g.flow>0&&h>0&&c.depth>.2f&&h>upstream){source=i;upstream=h;}
            if(!rim)continue;
            auto q=g.basin(p);
            if(h==0&&c.bed<0)boundary[i]=1;
            if(g.flow>0&&h>0&&c.depth>.25f&&q.y-fabsf(q.x)>high){
                spring=i;high=q.y-fabsf(q.x);
            }
        }
        if(spring<0)spring=source;
        initial=volume();
        supply=g.flow;
        refresh();
    }
    void activate(int i){
        if(wet[i])return;
        wet[i]=1;
        route.push_back(i);
    }
    void refresh(){
        mapped=0;
        route.clear();std::fill(wet.begin(),wet.end(),0);
        for(int i=0;i<count;i++){
            const auto& c=cells[i];
            if(c.depth>0||c.qx||c.qz||boundary[i]||spring==i)activate(i);
            surface[i]={head(i),float(c.depth)};
        }
        ++revision;
    }
    // A face sees a union of intervals. Separate sticks leave separate
    // openings below and above them, even when they occupy one water cell.
    static void insert(std::vector<Gate>& intervals,Gate g){
        for(auto it=intervals.begin();it!=intervals.end();){
            if(it->member!=g.member||it->top<g.bottom||it->bottom>g.top){++it;continue;}
            g.bottom=std::min(g.bottom,it->bottom);g.top=std::max(g.top,it->top);
            it=intervals.erase(it);
        }
        intervals.insert(std::lower_bound(intervals.begin(),intervals.end(),g.bottom,
            [](const Gate& a,float y){return a.bottom<y;}),g);
    }
    // Slice a solid triangle along each sub-face centreline. The projection
    // spans only the actual cross-section, including diagonal members.
    static void slice(std::map<int,Face>& target,V3 a,V3 b,V3 c,int member){
        for(int axis:{0,1}){
            int u=axis?2:0,v=axis?0:2;
            auto grid=[](float x){return (x+WorldSpec::half)/pitch;};
            int lo=std::max(0,int(grid(std::min({a[v],b[v],c[v]}))*lanes));
            int hi=std::min(n*lanes-1,int(grid(std::max({a[v],b[v],c[v]}))*lanes));
            for(int j=lo;j<=hi;j++){
                float at=(j+.5f)*pitch/lanes-WorldSpec::half;
                V3 cuts[3];int used=0;
                auto line=[&](V3 p,V3 q){
                    if((p[v]<=at)==(q[v]<=at))return;
                    cuts[used++]=blend(p,q,(at-p[v])/(q[v]-p[v]));
                };
                line(a,b);line(b,c);line(c,a);
                if(used!=2)continue;
                V3 p=cuts[0],q=cuts[1];
                if(p[u]>q[u])std::swap(p,q);
                float x=grid(p[u])-.5f,y=grid(q[u])-.5f;
                for(int k=std::max(0,int(floorf(x)));k<=std::min(n-2,int(floorf(y)));k++){
                    float h=p.y,l=q.y;
                    if(y>x+.00001f){
                        h=blend(p.y,q.y,saturate((k-x)/(y-x)));
                        l=blend(p.y,q.y,saturate((k+1-x)/(y-x)));
                    }
                    int id=axis?(j/lanes+n*k):(k+n*(j/lanes));
                    if(fabsf(h-l)>.00001f)insert(target[2*id+axis][j%lanes],{std::min(h,l),std::max(h,l),member});
                }
            }
        }
    }
    template<class W>void barriers(const W& w){
        if(stone!=w.rockRevision){
            rockGates.clear();mapped=0;
            inspected.assign(w.rockIndex.bins.size(),0);
            projected.assign(w.props.v.size()/3,0);
            stone=w.rockRevision;structure=-1;
        }
        // A face reaches half a metre ahead. Project each rock triangle
        // once when the advancing front first comes within that distance.
        auto& grid=w.rockIndex;
        auto& v=w.props.v;
        for(;mapped<route.size();++mapped){
            auto p=position(route[mapped]);
            for(int z=grid.cell(p.y-pitch);z<=grid.cell(p.y+pitch);z++)
                for(int x=grid.cell(p.x-pitch);x<=grid.cell(p.x+pitch);x++){
                    int slot=z*grid.n+x;
                    if(inspected[slot])continue;
                    inspected[slot]=1;
                    for(auto k:grid.bins[slot]){
                        if(projected[k/3]||(v[k].attrs&255)!=Stone)continue;
                        projected[k/3]=1;structure=-1;
                        auto shift=Y*grid.offset(v[k]);
                        slice(rockGates,shaping::xyz(v[k])+shift,shaping::xyz(v[k+1])+shift,shaping::xyz(v[k+2])+shift,-1);
                    }
                }
        }
        if(structure==w.housing.revision)return;
        structure=w.housing.revision;
        gates=rockGates;
        for(auto& m:w.housing.members){
            int k=m.house<0?m.slot:-1;
            auto& v=w.housing.solids.v;
            for(int i=m.first;i<m.end;i+=3)if((v[i].attrs&255)!=Leaf)
                slice(gates,shaping::xyz(v[i]),shaping::xyz(v[i+1]),shaping::xyz(v[i+2]),k);
        }
        std::fill(blocked.begin(),blocked.end(),0);
        for(auto& [k,f]:gates)blocked[k]=1;
    }
    float opening(int k,float bottom,float top)const{
        if(!blocked[k]||top<=bottom)return 1;
        float cut=0;
        for(auto& lane:gates.at(k)){
            float last=bottom;
            for(auto& g:lane){
                float next=std::min(g.top,top);
                cut+=std::max(0.f,next-std::max(g.bottom,last));
                last=std::max(last,next);
            }
        }
        return saturate(1.f-cut/((top-bottom)*lanes));
    }
    template<class W>void loads(W& w){
        auto& nodes=w.housing.structure.nodes;
        if(nodes.empty())return;
        for(auto& j:nodes)j.hydraulic=0;
        for(auto& [key,face]:gates){
            int i=key/2,b=i+(key%2?n:1);
            if(cells[i].depth+cells[b].depth<.00001)continue;
            auto force=[](float level,Gate g){
                float h=std::max(0.f,level-g.bottom),d=std::max(0.f,level-g.top);
                return 4905.f*(h*h-d*d)*pitch/lanes;
            };
            for(auto& lane:face)for(auto& g:lane){
                if(g.member<0||g.member>=int(nodes.size()))continue;
                auto& j=nodes[g.member];
                g.bottom=std::max(g.bottom,std::max(cells[i].bed,cells[b].bed));
                if(g.bottom>=g.top)continue;
                float load=fabsf(force(head(i),g)-force(head(b),g));
                float q=key%2?cells[i].qz:cells[i].qx;
                float depth=std::max(.035f,float(cells[q>0?i:b].depth));
                float wetHeight=std::clamp(std::max(head(i),head(b))-g.bottom,0.f,g.top-g.bottom);
                load+=500*sq(q/depth)*wetHeight*(pitch/lanes);
                auto at=up(position(i),.5f*(g.top+g.bottom));
                j.hydraulic+=load*(1+simd_distance(at,j.pin)/std::max(.055f,j.member->diameter));
            }
        }
        for(auto& j:nodes)if(j.hydraulic>0){
            if(!w.housing.structure.unstable(w).empty())w.housing.settleFrame(w);
            break;
        }
    }
    void solve(float dt){
        if(spring>=0){
            double add=double(supply)*dt;
            incoming+=add;cells[spring].depth+=add/area;
        }
        const size_t size=route.size();
        for(size_t a=0;a<size;a++){
            int i=route[a];
            predicted[i]=0;
            auto& c=cells[i];
            if(boundary[i]){
                double change=std::max(0.f,-c.bed)-c.depth;
                if(change>0)incoming+=change*area;else outgoing-=change*area;
                c.depth+=change;
            }
        }
        // Local inertial flux with a donor limit. Each edge is visited once
        // whether the positive or negative side is dry.
        auto edge=[&](int i,int b,float& q,int axis){
            float hi=head(i),hb=head(b);
            float top=std::max(hi,hb),bed=std::max(cells[i].bed,cells[b].bed);
            float h=top-bed;
            if(h<=.00001f||(!q&&fabsf(hi-hb)<.000003f)){q=0;return;}
            float open=opening(i*2+axis,bed,top);
            float flux=(q+dt*9.81f*h*(hi-hb)/pitch)/(1+dt*(.34f+.085f*fabsf(q)/std::max(.001f,h*h)));
            float maxQ=h*std::min(4.f,sqrtf(9.81f*h));
            q=std::clamp(flux,-maxQ,maxQ)*open;
            if(q==0)return;
            // Delay marking new recipients as processed until every face
            // of the current frontier has been evaluated.
            for(int j:{i,b})if(!wet[j]){wet[j]=2;route.push_back(j);predicted[j]=0;}
            predicted[q>0?i:b]+=fabsf(q)*dt/pitch;
        };
        for(size_t a=0;a<size;a++){
            int i=route[a];auto& c=cells[i];
            if(i%n!=n-1)edge(i,i+1,c.qx,0);
            if(i<count-n)edge(i,i+n,c.qz,1);
            if(i%n&&wet[i-1]!=1)edge(i-1,i,cells[i-1].qx,0);
            if(i>=n&&wet[i-n]!=1)edge(i-n,i,cells[i-n].qz,1);
        }
        for(size_t a=size;a<route.size();a++)wet[route[a]]=1;
        for(int i:route)scale[i]=predicted[i]>cells[i].depth?float(cells[i].depth/predicted[i])*.999999f:1;
        auto send=[&](int i,int b,float& q){
            if(!q)return;
            q*=scale[q>0?i:b];
            double depth=double(q)*dt/pitch;
            cells[i].depth-=depth;cells[b].depth+=depth;
        };
        for(int i:route){
            auto& c=cells[i];
            send(i,i+1,c.qx);send(i,i+n,c.qz);
        }
        for(int i:route)surface[i]={head(i),float(cells[i].depth)};
        ++revision;
    }
    // Bed height changes consume space, never water. Recompute from
    // original columns so a second edit and a reload agree exactly.
    void banks(Bed& bed){
        if(bed.changes.empty())return;
        std::vector<int> changed;
        for(auto s:bed.changes)changed.push_back(id(WorldSpec::centre(s)));
        bed.changes.clear();
        std::sort(changed.begin(),changed.end());
        changed.erase(std::unique(changed.begin(),changed.end()),changed.end());
        for(int i:changed){
            int x=(i%n)*8-WorldSpec::columns/2,z=(i/n)*8-WorldSpec::columns/2;
            double volume=0;
            for(int j=0;j<8;j++)for(int k=0;k<8;k++){
                auto it=bed.addresses.find(WorldSpec::key(x+k,z+j));
                if(it==bed.addresses.end())continue;
                auto& c=bed.cells[it->second];
                volume+=(c.volume()-c.initial)/cubicMetre;
            }
            cells[i].bed=bed.terrain->height(position(i))+float(volume/area);
            surface[i]={head(i),float(cells[i].depth)};
            activate(i);
        }
    }
    template<class W>void floatWood(W& w,float dt){
        bool woke=false;
        for(auto& b:w.forest.wood){
            if(b.hinge>=0)continue;
            for(const auto& l:b.shape.limbs){
                if(l.role==TreeRole::Foliage)continue;
                V3 a=b.pose.point(l.a),end=b.pose.point(l.b);
                float length=simd_distance(a,end);
                int steps=std::max(1,int(ceilf(length/.3f)));
                for(int j=0;j<steps;j++){
                    float t=(j+.5f)/steps;
                    V3 p=blend(a,end,t);
                    float r=std::max(.001f,blend(l.r0,l.r1,t));
                    float wet=saturate(.5f+.5f*(height(p.xz)-p.y)/r);
                    if(!wet)continue;
                    if(b.resting){if(!b.wake()){b.resting=true;break;}woke=true;}
                    float kg=pi*r*r*wet*length/steps*1000;
                    V3 v=up(current(p.xz),0)-b.motion.velocityAt(b.pose,p);
                    V3 f=kg*(Y*9.81f+v*std::min(4.f,1.25f+simd_length(v)));
                    b.motion.impulse(b.pose,p,f*dt);
                }
            }
        }
        if(woke)w.forest.rebuild();
    }
    template<class W>void advance(W& w,double dt){
        banks(w.bed);
        if(dt<=0)return;
        remainder+=dt;
        while(remainder>=tick-1.e-9){
            remainder-=tick;
            barriers(w);
            solve(float(tick*.5));solve(float(tick*.5));
            loads(w);
        }
        floatWood(w,float(dt));
    }
};
}
