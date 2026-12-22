#pragma once
#include "Inventory.hpp"
#include <set>
#include <stdexcept>

namespace sw::work {
// Portable instructions use local coordinates and previous step numbers.
// Only an active job has world identities.
enum class Op : uint8_t { Strike, Split, Scrape, Grind, Bend, Twist, Bind, Unbind, Place, Hinge, String, Weave, Guide, Basket, Include, Count };
inline constexpr const char* verbs[]={"Strike","Split","Scrape","Grind","Bend","Twist","Bind","Unbind","Place","Hinge","String","Weave","Guide","Weave basket","Include"};
inline const char* verb(Op op){return verbs[int(op)];}
struct Role {
    Item kind=Item::Stone;
    float length=0,diameter=0,tolerance=.35f;
    bool sharp=false;
    int from=-1;
    // Zero is an unconstrained model from a sketch or older journal.
    int substance=0;
    static int match(const Artifact& a){
        return a.item==Item::Stone?1+int(cells::kind(a)):0;
    }
    bool fits(const Artifact& a)const{
        auto within=[&](float want,float have){return !want||fabsf(want-have)<=want*tolerance+.0001f;};
        return (kind==a.item||((kind==Item::Stick||kind==Item::Log)&&material(a).kind==Substance::Wood))
            &&(!substance||substance==match(a))&&within(length,a.length)&&within(diameter,a.diameter)&&(!sharp||measure(a).sharp());
    }
    static Role observed(const Artifact& a){return {a.item,a.length,a.diameter,.45f,false,-1,match(a)};}
};
struct Step {
    Op op=Op::Strike;
    Role target{},tool{};
    V3 at{},angles{},grip{};
    float effort=10,goal=0;
    int side=0;
    std::string include;
    int strands=6;
    bool needsTool()const{return op<=Op::Grind||op==Op::Bind||op==Op::Twist||op==Op::String||op==Op::Weave;}
    bool placed()const{return op==Op::Place||op==Op::Hinge;}
    bool valid(int i)const{
        auto role=[&](const Role& r){
            return validItem(r.kind)&&r.length>=0&&r.length<=30&&r.diameter>=0&&r.diameter<=5&&
                r.substance>=0&&r.substance<=int(cells::Kind::Mixed)+1&&r.tolerance>=0&&r.tolerance<=2&&r.from>=-1&&r.from<i;
        };
        auto vector=[](V3 v){return simd_all(simd_abs(v)<=100.f);};
        return strands>=2&&strands<=40&&op<Op::Count&&role(target)&&role(tool)&&vector(at)&&vector(angles)&&vector(grip)&&
            effort>0&&effort<=50&&goal>=0&&goal<=10&&(side==0||side==1)&&
            ((op==Op::Include)==!include.empty())&&(op!=Op::Guide||recipeFor(target.kind));
    }
};
struct Design {
    std::string id,name,description,author,collection,parent;
    int revision=1;
    std::vector<Step> steps;
    std::string key()const{return id+"@"+std::to_string(revision);}
};
struct Book {
    std::map<std::string,Design> entries;
    static void require(bool ok){if(!ok)throw std::runtime_error("Invalid or incompatible recipe book");}
    // Expand on demand. Subplans cannot refer to a caller's work or skip
    // ahead. Their last result becomes the output of the inclusion.
    void expand(const std::string& key,std::vector<Step>& out,std::set<std::string>& stack,
                std::set<std::string>* closure=nullptr)const{
        auto it=entries.find(key);
        require(it!=entries.end()&&stack.size()<24&&stack.insert(key).second);
        if(closure)closure->insert(key);
        auto& d=it->second;
        require(!d.id.empty()&&d.id.size()<=80&&!d.name.empty()&&d.name.size()<=160&&
            d.collection.size()<=160&&d.author.size()<=160&&d.description.size()<=2048&&d.parent.size()<=160&&d.revision>=1&&d.revision<=1000000&&
            !d.steps.empty()&&d.steps.size()<=512&&d.key()==key);
        std::vector<int> links;
        for(auto s:d.steps){
            require(out.size()<1024&&s.valid(int(links.size())));
            if(s.op==Op::Include)expand(s.include,out,stack,closure);
            else{
                for(auto* p:{&s.target,&s.tool})if(p->from>=0)p->from=links[p->from];
                out.push_back(s);
            }
            links.push_back(int(out.size())-1);
        }
        stack.erase(key);
    }
    std::vector<Step> plan(const std::string& key)const{
        std::vector<Step> result;
        std::set<std::string> stack;
        expand(key,result,stack);
        return result;
    }
    void validate()const{
        require(entries.size()<=2048);
        size_t total=0;
        for(auto& [k,d]:entries){total+=plan(k).size();require(total<=65536);}
    }
    Book subset(const std::set<std::string>& keys)const{
        Book b;
        std::set<std::string> ids,stack;
        for(auto& k:keys){std::vector<Step> steps;expand(k,steps,stack,&ids);}
        for(auto& k:ids)b.entries.emplace(k,entries.at(k));
        return b;
    }
};
inline Book starters(){
    Book b;
    auto add=[&](std::string id,std::string name,std::vector<Step> steps){
        Design d{"field."+id,name,"","Hewn","Field guides","",1,steps};
        d.description=std::to_string(steps.size())+(steps.size()==1?" step / ":" steps / ")+verb(steps[0].op);
        b.entries.emplace(d.key(),d);
    };
    for(auto& r:recipes){
        Step s;
        s.op=r.item==Item::Cord?Op::Twist:Op::Guide;
        s.target.kind=r.item==Item::Cord?Item::Fibre:r.item;
        s.tool.kind=Item::Fibre;
        if(r.item==Item::Stone){s.op=Op::Strike;s.tool.kind=Item::Stone;s.at.x=.19f;s.effort=24;}
        if(r.item==Item::Bow){s.op=Op::String;s.target.kind=s.tool.kind=Item::Stick;}
        add(itemName(r.item),r.item==Item::Stone?"Knap stone":itemName(r.item),{s});
    }
    Step screen{Op::Weave,{Item::Stick},{Item::Stick}};
    screen.at.x=.32f;
    add("screen","Woven screen",{screen});
    add("basket","Woven basket",{{Op::Basket,{Item::Stick}}});
    Step point{Op::Scrape,{Item::Stick},{Item::Stone}};
    point.effort=18;point.tool.sharp=true;
    std::vector<Step> passes;
    for(int k=0;k<12;k++){
        point.angles={0,-k*pi*.5f,.23f};point.target.from=k-1;
        passes.push_back(point);
    }
    add("stake","Sharpened stake",passes);
    Step lash{Op::Bind,{Item::Stick},{Item::Stone}};
    lash.tool.sharp=false;lash.at={.02f,.27f,0};lash.angles.z=-pi*.5f;lash.grip=-Y*.19f;
    add("hatchet","Bind a stone to a handle",{lash});
    std::vector<Step> roof;
    for(int k=0;k<12;k++){
        int side=(k%2)?1:-1;
        Step s{Op::Place,{Item::Log,3.f}};
        s.at={side*.52f,1.25f,(k-5.5f)*.063f};
        s.angles.z=side*.62f;
        s.side=1;
        roof.push_back(s);
    }
    add("frame","A-frame shelter",roof);
    return b;
}
struct Job {
    std::vector<Step> steps;
    std::vector<uint64_t> done;
    uint64_t target=0,tool=0;
    V3 site{};
    bool anchored=false;
    bool active()const{return done.size()<steps.size();}
    void start(std::vector<Step> script){*this={};steps=std::move(script);}
    ArtifactRef choose(const Inventory& bag,const Role& role,uint64_t pinned,uint64_t except=0)const{
        if(role.from>=0){
            if(size_t(role.from)>=done.size())return {};
            pinned=done[role.from];
            if(!pinned)return {};
        }
        auto fits=[&](ArtifactRef a){return a&&a->id!=except&&role.fits(*a);};
        if(pinned){auto a=bag.find(pinned);return fits(a)?a:ArtifactRef{};}
        if(fits(bag.hauled()))return bag.hauled();
        for(auto& a:bag.stock())if(fits(a))return a;
        return {};
    }
};
struct Record {
    Step step;
    uint64_t a=0,b=0,out=0;
    std::vector<uint64_t> supplies;
};
struct Notebook {
    Job job;
    std::vector<Record> history;
    void log(Record r){
        if(history.size()==512)history.erase(history.begin());
        history.push_back(r);
    }
    std::vector<Step> trace(std::set<uint64_t> need,std::map<uint64_t,int>& prior)const{
        std::vector<Record> used;
        for(auto it=history.rbegin();it!=history.rend();++it)if(!it->step.placed()&&need.erase(it->out)){
            used.push_back(*it);
            if(it->a)need.insert(it->a);
            if(it->b)need.insert(it->b);
            need.insert(it->supplies.begin(),it->supplies.end());
        }
        std::vector<Step> plan;
        for(auto it=used.rbegin();it!=used.rend();++it){
            auto s=it->step;
            s.target.from=prior.contains(it->a)?prior[it->a]:-1;
            s.tool.from=prior.contains(it->b)?prior[it->b]:-1;
            prior[it->out]=int(plan.size());plan.push_back(s);
        }
        return plan;
    }
    std::vector<Step> learn(uint64_t result)const{
        std::map<uint64_t,int> prior;
        return trace({result},prior);
    }
};
}
