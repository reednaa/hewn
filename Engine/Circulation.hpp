#pragma once
#include "BodyBlood.hpp"

namespace sw::anatomy {

// A packet is a conserved volume, independent of the detail used for drawing.
// Each packet has exactly one owner until it leaves the circulation. Pressure
// is in game units. Each edge integrates fractional packet flux between ticks.
struct Circulation {
    enum Lane {Arterial,Capillary,Venous};
    static constexpr int Left=3*Parts,Right=Left+1,LungL=Right+1,LungR=LungL+1,Count=LungR+1;
    static constexpr int node(int part,Lane lane){return part*3+lane;}
    static constexpr int parent[Parts]={Neck,Chest,-1,Chest,Belly,Chest,Chest,LArm,RArm,LFore,RFore,
                                       Hips,Hips,LThigh,RThigh,LCalf,RCalf};
    struct Channel {
        std::vector<uint16_t> packets;
        int capacity=0;
        float rest=0,pressure=0,displacement=0,leak=0,internal=0;
        float fill()const{return capacity?float(packets.size())/capacity:0;}
        uint16_t take(){
            uint16_t id=packets.front();
            packets.erase(packets.begin());
            return id;
        }
    };
    struct Edge {int from,to;float conductance,remainder=0;};
    struct Pool {int part;V3 at;int units;};
    std::array<Channel,Count> channels;
    std::vector<Edge> edges;
    std::vector<Pool> trapped;
    float rate=0,output=0,returnFlow=0;
    int beats=0;
    void init(const Blood& blood){
        if(!edges.empty())return;
        auto& cells=circulation().cells;
        std::array<int,Parts> index{};
        for(int i=0;i<int(cells.size());i++){
            auto& c=cells[i];
            int k=c.part;
            auto tissue=sections()[k].at(c.p);
            int lane=index[k]++%10;
            int id=node(k,lane<2?Arterial:lane<6?Capillary:Venous);
            if(tissue==Heart)id=i%2?Left:Right;
            if(tissue==LeftLung||tissue==RightLung)id=tissue==LeftLung?LungL:LungR;
            auto& chamber=channels[id];
            ++chamber.capacity;
            if(blood.state[i]==Blood::Wet)chamber.packets.push_back(uint16_t(i));
        }
        if(blood.inside)trapped.push_back({Chest,{},blood.inside});
        // Set the branch resistances for a resting flow split between beds.
        std::array<float,Parts> demand{},downstream{};
        auto link=[&](int a,int b,float scale){edges.push_back({a,b,scale});};
        for(int k=0;k<Parts;k++){
            int depth=0;
            for(int j=parent[k];j>=0;j=parent[j])++depth;
            auto& a=channels[node(k,Arterial)];auto& b=channels[node(k,Capillary)];
            auto& v=channels[node(k,Venous)];
            a.rest=1.f-.064f*depth;b.rest=.35f;v.rest=.095f+.021f*depth;
            demand[k]=.048f*b.capacity;
            for(int j=k;j>=0;j=parent[j])downstream[j]+=demand[k];
        }
        channels[Left].rest=channels[Right].rest=.02f;
        channels[LungL].rest=channels[LungR].rest=.21f;
        link(Left,node(Chest,Arterial),680.f);
        for(int k=0;k<Parts;k++){
            int a=node(k,Arterial),b=node(k,Capillary),v=node(k,Venous),j=parent[k];
            if(j>=0){
                link(node(j,Arterial),a,downstream[k]/.064f);
                link(v,node(j,Venous),downstream[k]/.021f);
            }
            link(a,b,demand[k]/(channels[a].rest-channels[b].rest));
            link(b,v,demand[k]/(channels[b].rest-channels[v].rest));
        }
        link(node(Chest,Venous),Right,2900);
        for(int i:{LungL,LungR}){
            link(Right,i,1280);
            link(i,Left,620);
        }
        for(auto& c:channels)c.pressure=c.rest*sq(c.fill());
    }
    template<class Damage>
    void pump(Blood& blood,float dt,float strength,float effort,const Damage& lost){
        init(blood);
        if(dt<=0)return;
        rate=strength>0?(1.26f+.83f*effort)*(.55f+.45f*strength):0;
        blood.beat+=dt*rate;
        if(blood.beat>=1){++beats;blood.beat-=1;}
        float squeeze=strength*sq(sinf(pi*saturate(blood.beat/.42f)));
        for(auto& c:channels)c.pressure=c.rest*sq(c.fill());
        // Both outflow valves require a positive pressure difference.
        // An empty chamber cannot eject, even at full contraction.
        channels[Left].pressure+=3.45f*squeeze*channels[Left].fill();
        channels[Right].pressure+=.79f*squeeze*channels[Right].fill();
        int ejected=0,returned=0;
        for(auto& e:edges){
            auto& a=channels[e.from];auto& b=channels[e.to];
            float conductance=e.conductance;
            if(e.from<Left&&e.to<Left)conductance*=1+.45f*effort;
            if(e.from<Left&&e.from%3==Arterial)
                conductance*=1-.93f*saturate(lost[e.from/3][Vessel]/19.f);
            if(e.from<Left&&e.from%3==Venous)
                conductance*=1-.90f*saturate(lost[e.from/3][Vein]/9.f);
            // Limit transfer to the supply present before the next step.
            float flux=dt*conductance*std::max(0.f,a.pressure-b.pressure);
            float amount=std::min(float(a.packets.size()),e.remainder+flux);
            int n=int(amount);
            a.displacement=fmodf(a.displacement+std::max(0.f,amount-e.remainder),4096.f);
            e.remainder=amount-n;
            if(!n)continue;
            if(e.from==Left)ejected+=n;
            if(e.to==Right)returned+=n;
            b.packets.insert(b.packets.end(),a.packets.begin(),a.packets.begin()+n);
            a.packets.erase(a.packets.begin(),a.packets.begin()+n);
        }
        float scale=60.f*5.f/blood.state.size();
        output+=dt*(scale*ejected/dt-output);
        returnFlow+=dt*(scale*returned/dt-returnFlow);
    }
    // A breached vessel can only spend packets present in its own section.
    // Residual pressure lets blood escape briefly after the heart stops.
    void spill(Blood& blood,int part,Lane lane,float external,float internal,float dt,float burst=0){
        auto& c=channels[node(part,lane)];
        float pressure=c.pressure;
        float speed=sqrtf(std::max(0.f,pressure));
        float volume=dt*blood.state.size()*speed;
        c.internal+=volume*internal;
        c.leak+=volume*external+burst;
        auto debit=[&](Blood::State state){
            blood.state[c.take()]=state;
            --blood.remaining;++blood.serial;
            c.displacement=fmodf(c.displacement+1,4096.f);
        };
        if(c.internal<1&&c.leak<1)return;
        float weight=0;
        for(auto& h:blood.holes)if(h.part==part)weight+=h.weight;
        while(!c.packets.empty()&&(c.internal>=1||c.leak>=1)){
            auto target=Blood::random(blood.serial+335)*weight;
            const Blood::Opening* outlet=nullptr;
            for(auto& h:blood.holes)if(h.part==part){
                outlet=&h;
                if((target-=h.weight)<=0)break;
            }
            if(c.internal>=1&&(c.internal>=c.leak||!outlet)){
                debit(Blood::Trapped);
                c.internal-=1;++blood.inside;
                V3 at=outlet?outlet->feed:V3{};
                auto pool=std::find_if(trapped.begin(),trapped.end(),[&](auto& s){return s.part==part;});
                if(pool==trapped.end())trapped.push_back({part,at,1});
                else ++pool->units;
            }else if(outlet){
                debit(Blood::Released);
                c.leak-=1;
                blood.eject(*outlet,outlet->feed,speed*(lane==Arterial?1.7f:.68f));
            }else break;
        }
        if(c.packets.empty())c.internal=c.leak=0;
        if(!weight)c.leak=0;
    }
};
}
