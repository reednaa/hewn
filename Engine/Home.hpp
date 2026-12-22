#pragma once
#include "Housing.hpp"
#include "PlantSweep.hpp"
#include "Survival.hpp"
#include <optional>

namespace sw {

// One work site per landscape. A finished house belongs to Housing and
// survives removal of the spindle. No separate list of completed steps.
struct Home {
    HousePlan site;
    int front=0;
    Stock spindle,feed,supplies;
    float angle=0,speed=0,turns=0;
    bool finding=false;
    bool marked()const{return !spindle.empty();}
    static const Cost& hardware(){
        static const Cost cost{{Item::Stick,3},{Item::Fibre,4}};
        return cost;
    }
    static V2 position(const HousePlan& p,int side){return p.world(1.05f,1.72f,side);}
    V2 position()const{return position(site,front);}
    template<class W>V3 base(const W& w)const{
        auto p=position();return up(p,w.ground(p.x,p.y));
    }
    template<class W>bool near(const W& w,Eye e)const{
        auto q=base(w)+Y*.48f;
        return simd_distance_squared(q,e.p)<=sq(3.45f)&&forage::clearSight(w,e.p,q);
    }
    static int count(const Stock& stock,Item item,HousePart part){
        return int(std::count_if(stock.begin(),stock.end(),[&](auto& a){
            return a->item==item&&houseFits(part,*a);
        }));
    }
    struct Stage {
        int house=-1,side=0,done=0;
        HousePart part=HousePart::Empty;
        Cost cost;
        bool repair=false;
        bool finished()const{return part==HousePart::Empty;}
        int need(Item item)const{
            for(auto s:cost)if(s.item==item)return s.count;
            return 0;
        }
    };
    Stage next(const Housing& h)const{
        using enum HousePart;
        Stage task;
        task.side=front;
        for(int i=0;i<int(h.houses.size());++i){
            auto& p=h.houses[i].plan;
            if(!simd_equal(p.center,site.center))continue;
            task.house=i;
            task.done=1+p.panelCount()+int(p.roof);
            for(int slot=0;slot<6;++slot)if(p.lost[slot]){
                task.repair=true;
                task.part=p.partAt(slot);
                task.side=slot==5?p.gable:slot?slot-1:front;
                int n=0;
                for(auto s:houseCost(task.part)){
                    int missing=0;
                    for(int j=0;j<s.count;j++)missing+=(p.lost[slot]>>n++)&1u;
                    if(missing)task.cost.push_back({s.item,missing});
                }
                return task;
            }
            // Put up two bearing frames first so the roof can go on
            // while the sides are still open. Respect any manual builds.
            if(p.complete())return task;
            if(!p.roof&&p.supportsRoof()){
                task.part=Roof;
                for(int k=0;k<4;k++)if(p.panels[k]==Door)task.side=k;
            }else for(int offset:{0,2,1,3}){
                task.side=(front+offset)&3;
                if(p.panels[task.side]!=Empty)continue;
                task.part=!p.hasDoor()?Door:offset==2?Wall:Window;
                break;
            }
            break;
        }
        if(task.house<0)task.part=Deck;
        task.cost=houseCost(task.part);
        return task;
    }
    int missing(const Stage& s,Item item)const{
        return std::max(0,s.need(item)-count(supplies,item,s.part));
    }
    int pairs(const Stage& s)const{
        int wanted=s.need(Item::Cord);
        // Put spare stems to work on the next frame while the player
        // gathers timber. Leave the current panel's raw flax intact.
        if(!s.repair&&s.done<5){
            constexpr HousePart following[]={HousePart::Door,HousePart::Wall,HousePart::Roof,
                                             HousePart::Window,HousePart::Window};
            for(auto req:houseCost(following[s.done]))if(req.item==Item::Cord)wanted+=req.count;
        }
        return std::max(0,std::min(4,wanted-count(supplies,Item::Cord,s.part))-int(feed.size()/2));
    }
    struct Guide {
        Stage stage;
        int node=-1,extraFlax=0;
        bool deposit=false,waiting=false;
        Item want=Item::Count;
    };
    // Show what can be brought on this trip. Loose flax can serve as
    // thatch OR be paired on the spindle, never both.
    template<class W>Guide guide(const W& w,Eye eye,std::optional<int> target={})const{
        Guide g;
        auto& s=g.stage;
        auto& inv=w.survival.inv;
        if(marked())s=next(w.housing);
        else{s.part=HousePart::Door;s.cost=hardware();}
        if(s.finished())return g;
        auto carry=[&](Item item){return count(inv.of(item),item,s.part);};
        g.extraFlax=std::max(0,missing(s,Item::Cord)-carry(Item::Cord)-int(feed.size()/2))*2;
        int targeted=target?*target:w.actions.resource(w,eye);
        float nearest=INFINITY;
        for(Item item:{Item::Fibre,Item::Stick,Item::Stone,Item::Log}){
            int need=missing(s,item)+(item==Item::Fibre?g.extraFlax:0);
            if(!need)continue;
            int have=carry(item);
            if(marked()&&have&&(item!=Item::Fibre||missing(s,item)||have>=2))g.deposit=true;
            if(have>=need)continue;
            if(!validItem(g.want))g.want=item;
            for(int i=0;i<int(w.survival.nodes.size());i++){
                auto& node=w.survival.nodes[i];
                if(node.item()!=item||validItem(node.tool)||!houseFits(s.part,*node.objects.front()))continue;
                float d=simd_distance_squared(eye.p,w.survival.focus(i));
                // Favour the two visible bundles on the starting path
                // while in reach. Once you leave, use local finds.
                if(!w.terrain&&!marked()&&i<3&&d<sq(Survival::reach+node.radius()))d*=.1f;
                if(i==targeted)d=0;
                if(d<nearest&&w.survival.canLift(node)){g.node=i;nearest=d;g.want=item;}
            }
        }
        if(!marked())return g;
        if(missing(s,Item::Cord)&&carry(Item::Cord))g.deposit=true;
        if(!validItem(g.want)&&!g.deposit&&missing(s,Item::Cord)&&!feed.empty())g.waiting=true;
        if((finding&&!near(w,eye))||(g.deposit&&(inv.hauled()||inv.grams()>inv.capacity()*.85f)))g.node=-1;
        return g;
    }
    static bool framePiece(const Artifact& a){
        return houseFits(HousePart::Door,a)&&(a.item==Item::Fibre||a.item==Item::Stick);
    }
    template<class W>std::string checkSite(const W& w,Eye e,const HousePlan& p,int side)const{
        auto q=position(p,side);
        if(marked())return "You already have a spindle";
        bool wet=w.ground(q.x,q.y)<.08f;
        if constexpr(requires{w.waterDepth(q);})if(w.terrain)wet=w.waterDepth(q)>.015f;
        if(wet||simd_distance(q,e.p.xz)<.58f)return "Leave dry space by the entrance";
        for(auto& n:w.survival.nodes)
            if(n.count()&&simd_distance(n.p.xz,q)<.23f+n.radius())return "Gather the material by the spindle";
        return {};
    }
    static std::string shortage(const Inventory& inv){
        for(auto s:hardware())
            if(count(inv.stock(),s.item,HousePart::Door)<s.count)
                return s.item==Item::Stick?"Gather three straight sticks":"Gather four flax stems";
        return {};
    }
    static void mark(Mesh& mesh,const HousePlan& p,int side,C c){
        V2 at=position(p,side);
        V3 foot=up(at,p.grade(at)),top=foot+Y*.59f;
        mesh.rod(foot,top,.019f,.019f,5,c,Bloom);
        for(float sign:{1.f,-1.f}){
            auto d=up(p.right(side)*.23f,.23f*sign);
            mesh.rod(top-d,top+d,.015f,.015f,5,c,Bloom);
        }
    }
    static int move(Inventory& inv,Stock& dest,HousePart part,Item item,int amount){
        int n=0;
        for(auto& a:inv.of(item)){
            if(n>=amount)break;
            ArtifactRef obj;
            if(houseFits(part,*a)&&inv.takeId(a->id,obj)){
                dest.push_back(obj);++n;
            }
        }
        return n;
    }
    int load(Inventory& inv,int maxPairs){
        int n=std::min(maxPairs,count(inv.stock(),Item::Fibre,HousePart::Door)/2);
        return move(inv,feed,HousePart::Door,Item::Fibre,n*2);
    }
    template<class W>bool stake(W& w,const HousePlan& p,int side){
        if(marked())return false;
        auto bag=w.survival.inv;
        Stock frame;
        for(auto s:hardware())
            if(move(bag,frame,HousePart::Door,s.item,s.count)!=s.count)return false;
        site=p;front=side;spindle=std::move(frame);
        load(bag,2);
        w.survival.inv=std::move(bag);
        return true;
    }
    // Wind drives a one-way spindle. Integrate angular travel on the same
    // fixed steps as the meadow. An idle wheel cannot bank work for later.
    float required()const{
        return feed.empty()?0.f:2.6f*(feed[0]->length+feed[1]->length);
    }
    template<class W>void advance(W& w,Eye eye,double dt){
        if(!marked()||dt<=0)return;
        if(finding&&near(w,eye))finding=false;
        constexpr double tick=1./120.;
        float t=w.meadow.clock;
        float height=spindle[0]->length-.07f;
        V3 hub=base(w)+Y*height;
        float radius=.25f*(spindle[1]->length+spindle[2]->length);
        for(double left=w.meadow.remainder+dt;left>=tick-1.e-9;left-=tick){
            t+=float(tick);
            float wind=simd_length(plantWind(hub,t,height));
            float target=wind*(feed.empty()?3.2f:2.45f)/radius;
            speed=blend(speed,target,float(tick)*3.f);
            float travel=speed*float(tick);
            angle=fmodf(angle+travel,tau);
            if(feed.empty())continue;
            turns+=travel/tau;
            if(turns<required())continue;
            turns-=required();
            auto cord=workshop::twist({feed[0],feed[1]});
            w.notebook.log({{work::Op::Twist,{Item::Fibre},{Item::Fibre}},feed[0]->id,feed[1]->id,cord->id});
            supplies.push_back(cord);
            feed.erase(feed.begin(),feed.begin()+2);
            if(feed.empty())turns=0;
            if(simd_distance(eye.p,hub)<4.f)w.actions.sound(Cue::Twist);
        }
    }

    template<class W>bool aimed(const W& w,Eye eye)const{
        if(!marked()||!near(w,eye))return false;
        auto d=base(w)+Y*(spindle[0]->length-.07f)-eye.p;
        return simd_dot(d,eye.forward())>0&&simd_length(cross(d,eye.forward()))<.38f;
    }
    template<class W>bool packUp(W& w,Eye eye){
        if(!aimed(w,eye))return false;
        // Leave delivered materials beside the post, including any that
        // never fit in the player's hands together.
        Stock loose=spindle;
        loose.insert(loose.end(),feed.begin(),feed.end());
        loose.insert(loose.end(),supplies.begin(),supplies.end());
        int i=0;
        for(auto s:stockCost(loose)){
            auto p=position()+site.front(front)*(.21f*i++);
            if(w.survival.drop(up(p,w.ground(p.x,p.y)),workshop::of(loose,s.item),site.right(front))<0)
                throw std::logic_error("Invalid spindle stock");
        }
        *this={};
        w.actions.flash("Spindle dismantled. Pick up the loose pieces.");
        w.actions.sound(Cue::Drop);
        return true;
    }
    template<class W>void draw(W& w)const{
        if(!marked())return;
        auto& g=w.moving;
        auto foot=base(w);
        V3 out=up(site.front(front),0),right=up(site.right(front),0);
        auto hub=foot+Y*(spindle[0]->length-.07f);
        shaping::rigid(g,spindle[0]->shape,shaping::along(hub-Y*(spindle[0]->length*.5f),Y,right));
        // Each crossed arm carries a pair of opposed flax vanes.
        for(int k=0;k<4;k++){
            float t=angle+k*pi*.5f;
            auto d=right*cosf(t)+Y*sinf(t),tangent=cross(out,d);
            auto center=hub+out*(.035f+.024f*(k%2));
            auto& arm=*spindle[1+k%2];
            if(k<2)shaping::rigid(g,arm.shape,shaping::along(center,d,out));
            auto& vane=*spindle[3+k];
            workshop::flexMesh(g,vane.shape,.037f,[&](V3 p){
                float f=p.y/vane.length+.5f;
                float r=.059f+(.48f*arm.length-.059f)*sinf(f*pi);
                return center+d*r+tangent*(.065f*sinf(f*tau)+p.x)+out*(p.z+.034f*sinf(f*tau));
            });
        }
        int coil=0,rod=0,small=0;
        auto show=[&](const ArtifactRef& obj){
            if(obj->item==Item::Cord){
                workshop::binding(g,*obj,shaping::along(foot+Y*(.16f+.063f*coil++),Y),.054f,.048f);
            }else if(obj->item==Item::Log){
                V2 p=site.world(1.63f+rod%2*.115f,0,front);
                V2 run=site.front(front)*(.5f*obj->length);
                auto seat=[&](V2 q){return up(q,w.ground(q.x,q.y)+.05f+.12f*(rod/2));};
                auto a=seat(p-run),b=seat(p+run);
                shaping::rigid(g,obj->shape,shaping::along((a+b)*.5f,b-a,right));++rod;
            }else{
                auto pos=foot+right*(.16f+.045f*(small%6))+out*(.048f*(small/6));
                shaping::rigid(g,obj->shape,shaping::along(pos+Y*(.48f*obj->length),Y,right));
                ++small;
            }
        };
        for(auto& obj:feed)show(obj);
        for(auto& obj:supplies)show(obj);
    }

    // The spindle is also usable on its own while a frame is underway.
    // Collecting a cord removes it from the next fitting's available stock.
    template<class W>bool tend(W& w,Eye eye){
        auto& a=w.actions;
        auto& inv=w.survival.inv;
        if(!marked()||!near(w,eye)||validItem(a.held)||w.housing.active)return false;
        if(stockCount(supplies,Item::Cord)){
            int n=std::erase_if(supplies,[&](auto& obj){return obj->item==Item::Cord&&inv.put(obj);});
            a.flash(n?"Collected "+std::to_string(n)+" cord":"Make room for cord");
            if(n)a.sound(Cue::Pickup);
            return n;
        }
        int n=load(inv,4-int(feed.size()/2));
        a.flash(n?"Loaded "+std::to_string(n)+" flax":feed.empty()?"Bring two flax per cord":"Spinning cord");
        if(n)a.sound(Cue::Drop);
        return n;
    }
    template<class W>bool work(W& w,Eye eye){
        auto& a=w.actions;
        auto& h=w.housing;
        auto& inv=w.survival.inv;
        if(h.active||a.swing>0||a.bow.drawing||w.tool.busy()||w.tool.load.volume()){
            a.flash("Finish the current action first");return false;
        }
        if(!marked()){
            if(auto need=shortage(inv);!need.empty()){a.flash(need);return false;}
            if(!a.buildMode(w))return false;
            h.survey=true;
            h.update(w,eye,inv);
            if(!h.valid){h.cycle();h.update(w,eye,inv);}
            return true;
        }
        if(!near(w,eye)){finding=true;a.flash("Return to the spindle by the gate");return false;}
        finding=false;
        if(validItem(a.held)&&!a.equip(w,Item::Count))return false;
        auto s=next(h);
        if(s.finished())return tend(w,eye);
        int delivered=0;
        for(auto req:s.cost)
            delivered+=move(inv,supplies,s.part,req.item,missing(s,req.item));
        delivered+=load(inv,pairs(s));
        a.haul.follow(w,eye);
        for(auto req:s.cost)if(missing(s,req.item)){
            a.flash(delivered?"Supplies delivered":feed.empty()?"Bring the missing materials":"Spinning cord");
            if(delivered)a.sound(Cue::Drop);
            return delivered;
        }
        bool ok=h.fitDelivery(w,eye,site,s.house,s.part,s.side,supplies);
        if(ok){w.updateCover();a.sound(Cue::Build);}
        a.flash(h.feedback);
        return ok;
    }
};
}
