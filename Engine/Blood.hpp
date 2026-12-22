#pragma once
#include "Gear.hpp"
#include "Contact.hpp"
#include <map>

namespace sw {

// Blood is coarser than the 2 mm tissue lattice. Each occupied cell
// carries the same volume. Addresses stay in the moving part's frame.
struct BloodGrid {
    struct Cell {V3 p;int part;bool trunk;};
    std::vector<Cell> cells;
    float pitch;
    explicit BloodGrid(float size):pitch(size){}
    struct Builder {
        BloodGrid& grid;
        std::map<int,int> indices;
        template<class Inside>
        void add(int part,V3 point,bool trunk,Inside inside){
            auto v=point/grid.pitch;
            int x=int(roundf(v.x)),y=int(roundf(v.y)),z=int(roundf(v.z));
            int key=(part<<24)|((x+128)<<16)|((y+128)<<8)|(z+128);
            auto i=indices.find(key);
            if(i!=indices.end()){if(trunk)grid.cells[i->second].trunk=true;return;}
            V3 p=V3{float(x),float(y),float(z)}*grid.pitch;
            if(!inside(p))return;
            indices[key]=int(grid.cells.size());
            grid.cells.push_back({p,part,trunk});
        }
        template<class Inside>
        void branch(int part,V3 a,V3 b,bool trunk,Inside inside){
            int n=1+int(simd_distance(a,b)*2/grid.pitch);
            for(int j=0;j<=n;j++)add(part,blend(a,b,float(j)/n),trunk,inside);
        }
    };
};

// Opening, transit through disrupted tissue, detached flight and rest are
// distinct states. A clot of blood cannot be in two of them at once.
struct Blood {
    struct Opening {int part;V3 p,n,feed;float area,weight;};
    struct Drop {
        int part;
        V3 p,v,mouth,normal;
        float travel,age,jet;
        uint32_t seed;
        bool film=false;
    };
    struct Spot {V3 p;int units;};
    std::vector<Opening> holes;
    std::vector<Drop> drops;
    std::vector<Spot> spots;
    enum State:uint8_t {Released,Wet,Trapped};
    std::vector<uint8_t> state;
    int remaining=0,inside=0,prior=0;
    float outDue=0,inDue=0,beat=0;
    bool dirty=false;
    uint32_t serial=0;
    int outside()const{return int(state.size())-inside-remaining-prior;}
    int escaped()const{
        int units=outside();
        for(auto& d:drops)if(d.travel>0)--units;
        return units;
    }
    int ml(int units)const{return state.empty()?0:int(lroundf(5000.f*units/state.size()));}
    float pulse()const{return .36f+1.65f*sq(saturate(1.f-fabsf(beat-.16f)*4.f))+
                                 .51f*sq(saturate(1.f-fabsf(beat-.47f)*6.f));}
    void init(const BloodGrid& grid,float reserve,float cavity){
        if(!state.empty())return;
        int n=int(grid.cells.size());
        remaining=std::clamp(int(lroundf(reserve*n)),0,n);
        inside=std::clamp(int(lroundf(cavity*n)),0,n-remaining);
        prior=n-remaining-inside; // loss before loading an older save
        state.assign(n,Wet);
        std::fill_n(state.begin(),prior,Released);
        std::fill_n(state.begin()+prior,inside,Trapped);
    }
    void open(int part,V3 p,V3 normal,float amount){
        for(auto& h:holes)if(h.part==part&&simd_distance_squared(h.p,p)<sq(.014f)&&simd_dot(normal,h.n)>.5f){
            h.area+=amount;
            h.p=blend(h.p,p,amount/h.area);
            h.n=unit(blend(h.n,normal,amount/h.area));
            h.feed=h.p;h.weight=h.area;
            return;
        }
        holes.push_back({part,p,normal,p,amount,amount});
    }
    // Couple a damaged vessel to its nearest opening on the same part.
    void connect(int part,V3 p,float weight){
        Opening* outlet=nullptr;
        float best=INFINITY;
        for(auto& h:holes)if(h.part==part){
            float d=simd_distance_squared(p,h.p);
            if(d<best){best=d;outlet=&h;}
        }
        if(outlet){
            outlet->weight+=weight;
            outlet->feed=blend(outlet->feed,p,weight/outlet->weight);
        }
    }
    static float random(uint32_t seed){return float(hash32(seed)>>8)/16777216.f;}
    // Drain the nearby blood first. As local supply falls, other filled
    // branches supply the puncture via the shared circulating volume.
    int drain(const BloodGrid& grid,int part,V3 source,State next,float pressure=0){
        int n=int(state.size()),best=-1;
        float distance=INFINITY;
        for(int i=0;i<n;i++)if(state[i]==Wet&&grid.cells[i].part==part){
            float d=simd_distance_squared(source,grid.cells[i].p);
            if(d<distance){distance=d;best=i;}
        }
        // When the nearby bed is depleted, the pump can replace the
        // outgoing cell with one from the shared supply during this tick.
        // Remove exactly one cell, even when the branch stays full.
        float refill=.96f*smooth(sq(.024f),sq(.065f),distance)*saturate(pressure*1.4f);
        int debit=best;
        if(best<0||random(serial+1495)<refill){
            debit=int(hash32(serial)%n);
            while(state[debit]!=Wet)debit=(debit+1)%n;
        }
        state[debit]=next;
        --remaining;++serial;
        if(next==Trapped)++inside;
        return best<0?debit:best;
    }
    void eject(const Opening& h,V3 start,float jet){
        float travel=std::clamp(simd_distance(start,h.p)/1.55f,.009f,.14f);
        drops.push_back({h.part,start,(h.p-start)/travel,h.p,h.n,travel,0,jet,serial});
    }
    // Isolated test volumes, including the standalone arm, have no heart.
    void advance(const BloodGrid& grid,float dt,float pressure,float external,float cavity,
                 int cavityPart,V3 cavityAt,float& reserve){
        beat=fmodf(beat+dt*1.36f*pressure,1.f);
        if(remaining<=0||dt<=0)return;
        int n=int(state.size());
        float drive=pressure*(.18f+.82f*reserve);
        float flow=dt*drive*n;
        inDue+=flow*cavity;
        while(inDue>=1&&remaining>0){
            inDue-=1;drain(grid,cavityPart,cavityAt,Trapped);
        }
        if(!holes.empty()){
            float total=0;
            for(auto& h:holes)total+=h.weight;
            outDue+=flow*external*(.60f+.64f*pulse());
            while(outDue>=1&&remaining>0){
                outDue-=1;
                float which=total*random(serial+335);
                auto* h=&holes.back();
                for(auto& q:holes)if((which-=q.weight)<=0){h=&q;break;}
                int i=drain(grid,h->part,h->feed,Released,drive);
                auto cell=grid.cells[i];
                V3 start=cell.part==h->part?cell.p:h->feed;
                // The last segment of the pressure path is the wound tract.
                float jet=(.38f+.8f*saturate(external*30))*drive*(.46f+pulse());
                eject(*h,start,jet);
            }
        }
        if(!remaining)inDue=outDue=0;
        reserve=float(remaining)/n;
    }
    // A resting cell wets its neighbours as the spot grows. Limit the
    // search to the pool rim so a long bleeding trail stays inexpensive.
    template<class W>
    void settle(const W& w,V3 hit,uint32_t seed){
        V3 p=hit;
        float ground=w.ground(p.x,p.z);
        bool land=fabsf(ground-p.y)<.017f;
        for(int k=0;k<18;k++){
            Spot* near=nullptr;
            for(auto& spot:spots)if(simd_distance_squared(p,spot.p)<sq(.019f)){near=&spot;break;}
            if(!near){spots.push_back({p,1});return;}
            if(!land||near->units<3||k==17){++near->units;return;}
            float angle=random(seed+uint32_t(k)*5723)*tau;
            p=hit+radial(angle)*(.019f+.012f*k);
            float next=w.ground(p.x,p.z);
            if(fabsf(next-ground)>.044f){p=hit;continue;}
            p.y=next;
        }
    }
    template<class W,class FrameAt,class Contact>
    void step(const W& w,float dt,FrameAt frame,Contact contact){
        for(size_t i=0;i<drops.size();){
            auto& d=drops[i];
            if(d.travel>0){
                d.travel-=dt;
                if(d.travel>0){d.p+=dt*d.v;++i;continue;}
                auto& current=frame(d.part,false);
                V3 normal=current.direction(d.normal);
                V3 mouth=current.point(d.mouth);
                V3 velocity=(mouth-frame(d.part,true).point(d.mouth))/dt;
                velocity*=std::min(1.f,3.f/std::max(.01f,simd_length(velocity)));
                V3 spread={random(d.seed+17),random(d.seed+953),random(d.seed+7331)};
                // Surface tension retains slower cells. Faster ones leave
                // in a narrow stream with a few scattered drops at the rim.
                d.film=random(d.seed+881)<.38f;
                float scatter=random(d.seed+183)<.75f?.12f:.53f;
                float speed=d.film?0.f:d.jet*(.67f+.50f*random(d.seed+491));
                d.v=velocity+normal*speed+(spread-.5f)*(d.film?.10f:scatter);
                d.p=mouth+normal*.006f;
                d.travel=0;
            }
            d.age+=dt;
            d.v=(d.v-9.81f*dt*Y)*(1-.30f*dt);
            V3 next=d.p+dt*d.v,hit;
            contact(next,d);
            if(sweepContact(w,d.p,next,hit)!=Impact::Flight){
                settle(w,hit,d.seed);
                d=drops.back();drops.pop_back();
            }else{
                d.p=next;++i;
            }
        }
    }
};
}
