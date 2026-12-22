#pragma once
#include "Storage.hpp"
#include "Connections.hpp"

namespace sw {
// A work site owns the components installed there, including incomplete builds.
// Its origin is fixed by the first piece. Loose cargo is separate from the frame.
struct ProjectSite {
    V3 p{};
    float yaw=0;
    Stock parts;
    bool near(Eye eye)const{return simd_distance(eye.p,p+Y*.32f)<2.85f;}
    float distance(Eye eye)const{return simd_distance(eye.p.xz,p.xz);}
    template<class W>
    bool set(const W& w,Eye eye,const ProjectSite& other){
        V2 at=Storage::site(eye);
        if(!w.bed.contains(at)||(!other.parts.empty()&&simd_distance(at,other.p.xz)<1.1f))return false;
        auto q=up(at,w.ground(at.x,at.y));
        if(!forage::clearSight(w,eye.p,q+Y*.25f)||w.waterDepth(at)>.01f||fabsf(w.floor(at)-q.y)>.1f)return false;
        for(auto& b:w.storage.baskets)if(simd_distance(at,b.p.xz)<.8f)return false;
        for(int k=0;k<8;k++){
            auto v=at+radial(k*pi/4).xz*.32f;
            if(fabsf(w.ground(v.x,v.y)-q.y)>.14f)return false;
        }
        p=q;yaw=eye.yaw;return true;
    }
    bool reclaim(Inventory& bag){
        if(parts.empty()||!bag.put(parts))return false;
        parts.clear();return true;
    }
};

struct Bloomery:ProjectSite {
    Stock charge;
    int64_t fuel=0,exhaust=0;
    float heat=20,air=0,soak=0,elapsed=0;
    bool lit=false;
    static constexpr std::array bill{Item::Stone,Item::Stone,Item::Stone,Item::Stick,Item::Cord};
    bool complete()const{return parts.size()==bill.size();}
    static bool accepts(size_t i,const Artifact& a){
        return i<bill.size()&&a.item==bill[i]&&a.milligrams()>=1000&&
            (a.item!=Item::Stone||(a.grams>=100&&!a.matter.iron&&!a.matter.slag));
    }
    bool reheating()const{return !charge.empty()&&charge.front()->matter.iron;}
    bool ready()const{return reheating()?heat>=850:!charge.empty()&&soak>=3;}
    bool feed(Inventory& bag,ArtifactRef obj){
        if(!obj||charge.size()>=128||reheating()||obj==bag.hauled())return false;
        if(obj->matter.iron){if(!charge.empty())return false;}
        else if(!obj->matter.ore||stockMilligrams(charge)+obj->milligrams()>3000000)return false;
        ArtifactRef input;
        if(!bag.takeId(obj->id,input))return false;
        charge.push_back(input);return true;
    }
    bool charWood(Inventory& bag,ArtifactRef obj){
        if(!obj||obj->item!=Item::Stick||obj->grams<4||obj==bag.hauled()||fuel>5000000)return false;
        ArtifactRef wood;
        if(!bag.takeId(obj->id,wood))return false;
        int64_t carbon=wood->milligrams()/4;
        fuel+=carbon;exhaust+=wood->milligrams()-carbon;
        return true;
    }
    // Integrate the same burn in the world and when pumping the bellows.
    void advance(float dt){
        if(dt<=0||(!lit&&heat==20))return;
        elapsed+=dt;
        while(elapsed>=.05f){
            elapsed-=.05f;
            int64_t burn=lit?std::min<int64_t>(fuel,20+int(80*air)):0;
            fuel-=burn;exhaust+=burn;
            if(!fuel)lit=false;
            float load=1+stockMilligrams(charge)*.00000032f;
            heat=std::clamp(heat+(burn*.094f-(heat-20)*.0029f)/load,20.f,1310.f);
            if(heat<20.1f)heat=20;
            air=std::max(0.f,air-.007f);
            if(!charge.empty()&&!reheating()&&heat>=1020)soak=std::min(3.f,soak+.05f);
        }
    }
    bool pump(){
        if(!fuel)return false;
        lit=true;air=1;advance(1);return true;
    }
    static ArtifactRef lump(uint64_t source,int64_t mg,float temp,bool iron){
        auto a=std::make_shared<Artifact>();
        a->id=specimenId(source,iron?0xb100:0x51a9);a->seed=uint32_t(a->id);
        a->item=Item::Stone;a->setMass(mg);
        (iron?a->matter.iron:a->matter.slag)=mg;
        a->matter.temperature=temp;
        RNG rng{a->seed};
        a->shape.stone(rng,{},V3{.88f,1.25f,1},iron?0x889099:0x413c3b,12,.06f,iron?Steel:Stone);
        auto scale=cbrtf(float(mg*1.e-6/((iron?7850:3100)*shaping::volumeEstimate(a->shape))));
        for(auto& v:a->shape.v){v.x*=scale;v.y*=scale;v.z*=scale;}
        auto box=shaping::bounds(a->shape);
        shaping::center(a->shape,box.mid());
        a->length=box.size().y;a->diameter=std::max(box.size().x,box.size().z);
        return a;
    }
    bool tap(Inventory& bag){
        if(!ready())return false;
        Stock result;
        if(reheating()){
            auto hot=std::make_shared<Artifact>(*charge[0]);
            hot->matter.temperature=heat;result.push_back(hot);
        }else{
            int64_t ore=0;
            for(auto& a:charge)ore+=a->matter.ore;
            int64_t metal=ore*63/100;
            if(metal<=0)return false;
            auto id=charge.front()->id;
            result={lump(id,metal,heat,true),lump(id,stockMilligrams(charge)-metal,heat,false)};
        }
        if(!bag.put(result))return false;
        bag.prefer(result.front()->id);charge.clear();soak=0;lit=false;air=0;
        return true;
    }
    void draw(Mesh& m)const{
        if(parts.empty())return;
        auto f=work::rotation(-Y*yaw,p);
        for(int i=0;i<std::min(3,int(parts.size()));i++){
            auto& a=parts[i];
            float r=std::clamp(a->diameter*.5f,.041f,.10f);
            shaping::rigid(m,a->shape,shaping::along(p+radial(tau*i/3)*.073f+Y*r,Y));
        }
        if(parts.size()>=4){
            m.rod(f.point({0,.08f,.044f}),f.point({0,.11f,.34f}),.026f,.041f,9,0x795036,Timber);
            m.rod(p+Y*.09f,p+Y*.31f,.118f,.073f,12,0x895438,Stone);
        }
        if(complete()){
            for(float h:{.125f,.165f,.225f})m.rod(p+Y*h,p+Y*(h+.011f),.145f-h*.20f,.144f-h*.20f,14,0xcfaa7a,Handle);
            m.rod(p+Y*.311f,p+Y*.314f,.063f,.063f,12,mixColor(0x241c17,0xff7331,heat/1310),heat>620?Lamp:Stone);
            for(int i=0;i<4;i++)m.rod(f.point({0,.108f+i*.014f,.345f}),f.point({0,.12f+i*.014f,.345f}),
                .083f,.068f,8,0x653921,Timber);
        }
    }
};

// The cart has two rails and two rotating wooden rollers. Each axle advances
// by the distance of its own contact, with radius measured on the fitted part.
struct Cart:ProjectSite {
    Stock cargo;
    bool hitched=false;
    std::array<float,2> spin{};
    static constexpr std::array bill{Item::Stick,Item::Stick,Item::Stick,Item::Stick,Item::Cord,Item::Cord};
    static bool accepts(size_t i,const Artifact& a){
        return i<bill.size()&&a.item==bill[i]&&(i>=4?a.length>=.25f:a.length>.38f&&a.diameter>=.012f);
    }
    bool complete()const{return parts.size()==bill.size();}
    float radius(int axle)const{return std::max(.006f,parts[2+axle]->diameter*.5f);}
    float width()const{return std::min(parts[2]->length,parts[3]->length)*.60f;}
    float span()const{return std::min(parts[0]->length,parts[1]->length)*.66f;}
    int limit()const{
        if(!complete())return 0;
        float tension=std::min(work::strength(*parts[4],radius(0)),work::strength(*parts[5],radius(1)));
        return int(std::min(45000.f,1000*tension/9.81f));
    }
    bool load(Inventory& bag,ArtifactRef obj){
        if(!obj||obj==bag.hauled()||stockMilligrams(cargo)+obj->milligrams()>1000LL*limit()||cargo.size()>=64)return false;
        ArtifactRef removed;
        if(!bag.takeId(obj->id,removed))return false;
        cargo.push_back(removed);return true;
    }
    template<class W>void move(const W& w,Eye eye,float dt){
        if(!hitched||!complete()||dt<=0)return;
        auto d=eye.p.xz-p.xz;
        float len=simd_length(d);
        if(len>3){hitched=false;return;}
        if(len<1.12f)return;
        auto q=p.xz+d/len*std::min(len-1.12f,dt*4.f);
        auto next=up(q,w.floor(q));
        if(!w.bed.contains(q)||fabsf(next.y-p.y)>.115f||simd_distance(w.constrain(q,p.xz),q)>.025f)return;
        float angle=atan2f(d.x,-d.y);
        for(int i=0;i<2;i++){
            float offset=(i-.5f)*span();
            auto old=work::rotation(-Y*yaw,p).point(Z*offset);
            auto now=work::rotation(-Y*angle,next).point(Z*offset);
            spin[i]=remainderf(spin[i]-simd_distance(old,now)/radius(i),tau);
        }
        p=next;yaw=angle;
    }
    void draw(Mesh& m)const{
        if(parts.empty())return;
        auto f=work::rotation(-Y*yaw,p);
        float spacing=parts.size()>=4?width():.30f;
        float deck=parts.size()>=4?2*std::max(radius(0),radius(1))+.02f:.062f;
        for(int i=0;i<2&&i<int(parts.size());i++){
            auto g=shaping::along({(i-.5f)*spacing,deck,0},Z);
            shaping::rigid(m,parts[i]->shape,shaping::combined(f,g));
        }
        for(int i=0;i<2&&i+2<int(parts.size());i++){
            V3 pin={0,radius(i),(i-.5f)*span()};
            auto g=shaping::along(pin,X,cosf(spin[i])*Y+sinf(spin[i])*Z);
            shaping::rigid(m,parts[i+2]->shape,shaping::combined(f,g));
            if(i+4<int(parts.size()))for(int s:{-1,1}){
                auto at=f.point({s*spacing*.5f,deck,pin.z});
                m.rod(at-Y*.012f,at+Y*.012f,.033f,.032f,7,0xcb9562,Handle);
            }
        }
        float h=deck+.025f;
        for(auto& a:cargo){
            auto box=shaping::bounds(a->shape);
            auto g=shaping::along(Y*(h+box.size().z*.5f),Z);
            shaping::rigid(m,a->shape,shaping::combined(f,g));
            h+=box.size().z;
        }
    }
};

struct Industry {
    Bloomery hearth;
    Cart cart;
    float cooling=0;
    template<class W>void advance(W& w,Eye eye,float dt){
        hearth.advance(dt);
        cart.move(w,eye,dt);
        if(dt>0){
            cooling+=dt;
            if(cooling>=1){
                int seconds=int(cooling);cooling-=seconds;
                auto& inv=w.survival.inv;
                auto cool=[&](const ArtifactRef& a){
                    auto cold=std::make_shared<Artifact>(*a);
                    cold->matter.temperature=std::max(20.f,a->matter.temperature-seconds*8);
                    return cold;
                };
                for(auto& a:inv.stock())if(a->matter.temperature>20)inv.updateTool(a,cool(a));
                auto stored=[&](Stock& stock){
                    for(auto& a:stock)if(a->matter.temperature>20)a=cool(a);
                };
                stored(cart.cargo);
                for(auto& basket:w.storage.baskets)stored(basket.contents);
                for(auto& node:w.survival.nodes)if(node.dropped)stored(node.objects);
            }
        }
        cart.draw(w.moving);hearth.draw(w.moving);
    }
    template<class W>std::string act(W& w,Eye eye,bool wagon,int action,ArtifactRef obj){
        auto& inv=w.survival.inv;
        ProjectSite& site=wagon?static_cast<ProjectSite&>(cart):static_cast<ProjectSite&>(hearth);
        if(!site.parts.empty()&&!site.near(eye))return "Move closer to the site";
        if(w.actions.swing>0||w.tool.busy()||w.tool.load.volume())return "Finish the current motion first";
        if(obj&&inv.find(w.actions.held)==obj)w.actions.equip(w,Item::Count);
        if(action==0){
            auto i=site.parts.size();
            if(!obj||obj==inv.hauled()||!(wagon?cart.accepts(i,*obj):hearth.accepts(i,*obj)))
                return "Select a suitable piece for the highlighted step";
            if(i==0&&!site.set(w,eye,wagon?static_cast<const ProjectSite&>(hearth):static_cast<const ProjectSite&>(cart)))
                return "Face clear, level ground within reach";
            ArtifactRef part;
            if(!inv.takeId(obj->id,part))return "Set the piece down first";
            site.parts.push_back(part);
            return "Fitted "+specimenName(*part);
        }
        if(action==5){
            if(wagon&&(!cart.cargo.empty()||cart.hitched))return "Unload and unhitch first";
            if(!wagon&&(hearth.lit||!hearth.charge.empty()))return "Bank the fire and empty the chamber first";
            if(!site.reclaim(inv))return "Make room for the components";
            if(wagon)cart={};
            else{hearth.exhaust+=hearth.fuel;hearth.fuel=0;hearth.heat=20;}
            return "Recovered the components";
        }
        if(wagon&&cart.complete()){
            if(action==1){cart.hitched=!cart.hitched;return cart.hitched?"Walk to pull the cart":"Cart parked";}
            if(action==2)return cart.load(inv,obj)?"Stowed on cart":"Choose a lighter load";
            if(action==3&&!cart.cargo.empty()&&inv.put(cart.cargo.back())){cart.cargo.pop_back();return "Unloaded";}
            return "Check your carrying space";
        }
        if(!wagon&&hearth.complete()){
            if(action==1)return hearth.charWood(inv,obj)?"Stick charred for fuel":"Select a stick to char";
            if(action==2)return hearth.feed(inv,obj)?"Loaded":"Select ore or one iron piece";
            if(action==3)return hearth.pump()?"Bellows pumped":"Char a stick first";
            if(action==4)return hearth.tap(inv)?"Iron ready to hammer":"Check the heat and pack space";
            if(action==6){
                hearth.lit=false;hearth.air=0;
                if(!hearth.charge.empty()&&inv.put(hearth.charge)){hearth.charge.clear();hearth.soak=0;}
                return hearth.charge.empty()?"Fire banked":"Make space to unload";
            }
        }
        return "Finish fitting the frame";
    }
};
}
