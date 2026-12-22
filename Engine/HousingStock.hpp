#pragma once
#include "HousingParts.hpp"

namespace sw {

// Only sections previously handled and set down by the player are staged.
// A naturally fallen object or an unhandled cut stays where it fell.
template<class W>
Stock houseYard(const W& w,V2 site) {
    Stock result;
    if constexpr(requires{w.forest.wood;}) {
        for(const auto& body:w.forest.wood){
            if(!body.resting||!body.record||body.record->item!=Item::Log)continue;
            if(simd_distance_squared(body.pose.origin.xz,site)>sq(4.35f))continue;
            result.push_back(body.record);
        }
    }
    return result;
}

template<class W>
bool useStaged(W& w,const Stock& staged) {
    if(staged.empty())return true;
    if constexpr(requires{w.forest.wood;w.forest.rebuild();}){
        auto& wood=w.forest.wood;
        std::vector<size_t> indices;
        for(const auto& a:staged){
            auto first=std::find_if(wood.begin(),wood.end(),[&](const auto& body){
                return body.resting&&body.record==a&&body.id==a->id;
            });
            if(first==wood.end())return false;
            indices.push_back(first-wood.begin());
        }
        std::sort(indices.begin(),indices.end());
        if(std::adjacent_find(indices.begin(),indices.end())!=indices.end())return false;
        for(auto i=indices.rbegin();i!=indices.rend();++i)wood.erase(wood.begin()+*i);
        w.forest.rebuild();
        return true;
    }
    return false;
}

// Return specific objects or leave the inventory untouched. A section that
// was hauled into the frame can leave in the same hauling slot.
inline bool reclaimHouseStock(Inventory& inv,const Stock& objects) {
    if(inv.put(objects))return true;
    if(inv.hauled())return false;
    size_t heavy=objects.size();
    for(size_t i=0;i<objects.size();i++){
        if(objects[i]->item!=Item::Log)continue;
        if(heavy==objects.size()||objects[i]->grams>objects[heavy]->grams)heavy=i;
    }
    if(heavy==objects.size())return false;
    Inventory candidate=inv;
    Stock rest=objects;
    rest.erase(rest.begin()+heavy);
    if(!candidate.haul(objects[heavy])||!candidate.put(rest))return false;
    inv=std::move(candidate);
    return true;
}

// If several individually hauled trunks are released together, they may
// exceed even an empty pack. Find clear ground beside the work before
// changing ownership of anything. Every resting body keeps its record.
template<class W,class Clear>
bool returnTimber(W& w,const HousePlan& plan,Inventory& inv,const Stock& returned,
                  int& setDown,Clear clear){
    setDown=0;
    if(reclaimHouseStock(inv,returned))return true;
    if constexpr(requires{w.forest.wood;w.forest.rebuild();}){
        Inventory candidate=inv;
        Stock logs,loose;
        for(const auto& a:returned)(a->item==Item::Log?logs:loose).push_back(a);
        if(logs.empty()||!candidate.put(loose))return false;
        std::stable_sort(logs.begin(),logs.end(),[](const auto& a,const auto& b){return a->grams>b->grams;});
        if(!candidate.hauled()&&candidate.haul(logs.front()))logs.erase(logs.begin());
        Stock check=inv.stock();
        if(inv.hauled())check.push_back(inv.hauled());
        if(!appendStock(check,returned))return false;
        using Bodies=std::decay_t<decltype(w.forest.wood)>;
        Bodies queue;
        std::vector<HouseRect> occupied;
        for(const auto& a:logs){
            if(candidate.put(a))continue;
            if(!a->shape.treeId||a->shape.limbs.empty())return false;
            float half=.5f*a->length;
            bool found=false;
            for(int i=0;i<20&&!found;i++){
                // Try the sides first, leaving the path to the entry clear.
                int side=(i+1)&3;
                V2 along=plan.right(side),out=plan.front(side);
                V2 q=plan.world(0,HousePlan::radius+.76f+(i/4)*.502f,side);
                HouseRect rest{q,along,out,half+.1f,.5f*a->diameter+.095f};
                if(!clear(rest)||std::any_of(occupied.begin(),occupied.end(),
                    [&](const auto& b){return rest.overlaps(b);}))continue;
                auto altitude=[&](V2 at){return w.ground(at.x,at.y);};
                float u=altitude(q-half*along),v=altitude(q+half*along);
                if(std::min(u,v)<.08f||fabsf(u-v)>1.65f)continue;
                auto& body=queue.emplace_back();
                body.pose=shaping::along(up(q,altitude(q)),up(along,(v-u)/a->length),up(out,0));
                body.record=a; body.shape=a->shape;
                body.grams=a->grams; body.id=a->id; body.resting=true;
                body.pose.origin.y-=body.clearance(w,body.pose);
                occupied.push_back(rest);
                found=true;
            }
            if(!found)return false;
        }
        inv=std::move(candidate);
        if(!queue.empty()){
            setDown=int(queue.size());
            for(auto& body:queue)w.forest.wood.push_back(std::move(body));
            w.forest.rebuild();
        }
        return true;
    }
    return false;
}

struct HouseTrade {
    Cost pay,back,missing;
    Stock fitted,retired,staged;
    Inventory after;
    bool tooHeavy=false;
    // Fill only the empty sockets. A damaged rail retains its previous
    // position and every neighboring member keeps its own identity.
    void repair(HousePlan& p,int slot,const Inventory& inv,const Stock& yard){
        *this=HouseTrade{};
        after=inv;
        auto type=p.partAt(slot);
        const auto& stock=p.stock[slot];
        int index=0,used=0;
        for(auto request:houseCost(type)){
            int need=0,shortage=0;
            for(int k=0;k<request.count;k++,index++){
                if(!(p.lost[slot]&(1u<<index))){
                    fitted.push_back(stock[used++]);
                    continue;
                }
                ++need;
                ArtifactRef fill;
                for(const auto& a:after.of(request.item))
                    if(houseFits(type,*a)&&after.takeId(a->id,fill))break;
                if(!fill&&request.item==Item::Log)for(const auto& a:yard){
                    if(!houseFits(type,*a)||std::find(staged.begin(),staged.end(),a)!=staged.end())continue;
                    fill=a;staged.push_back(a);break;
                }
                if(!fill)++shortage;
                else fitted.push_back(std::move(fill));
            }
            if(need)pay.push_back({request.item,need});
            if(shortage)missing.push_back({request.item,shortage});
        }
        if(!missing.empty())return;
        fitted.insert(fitted.end(),stock.begin()+used,stock.end());
        p.lost[slot]=0;
    }
    void plan(HousePart type,const Stock& installed,const Inventory& inv,const Stock& yard={},
              bool weave=false,bool retain=false){
        *this=HouseTrade{};
        after=inv;
        if(weave||retain)fitted=installed;
        if(retain)return;
        Stock pool=weave?Stock{}:installed;
        for(auto request:weave?brushCost():houseCost(type)){
            for(auto& obj:pool){
                if(!request.count)break;
                if(!obj||obj->item!=request.item||!houseFits(type,*obj))continue;
                fitted.push_back(std::move(obj));
                --request.count;
            }
            if(!request.count)continue;
            pay.push_back(request);
            for(const auto& obj:inv.of(request.item)){
                if(!request.count)break;
                if(weave&&request.item==Item::Stick ? !fitsBrush(*obj) : !houseFits(type,*obj))continue;
                ArtifactRef taken;
                if(!after.takeId(obj->id,taken))continue;
                fitted.push_back(std::move(taken));
                --request.count;
            }
            if(request.item==Item::Log)for(const auto& obj:yard){
                if(!request.count)break;
                if(!houseFits(type,*obj))continue;
                staged.push_back(obj);
                fitted.push_back(obj);
                --request.count;
            }
            if(request.count)missing.push_back(request);
        }
        // Arrange only the actual timbers just selected. Prefer a matched
        // pair of posts over a tall spike beside the door, and give the
        // two longest rafters to the crossed front braces.
        if(installed.empty()&&missing.empty()&&!weave){
            auto longer=[](const auto& a,const auto& b){return a->length>b->length;};
            if(type==HousePart::Roof)std::stable_sort(fitted.begin(),fitted.begin()+4,longer);
            if(type==HousePart::Door){
                float best=INFINITY;
                int crossbar=2;
                for(int i=0;i<3;i++){
                    float a=fitted[(i+1)%3]->length,b=fitted[(i+2)%3]->length;
                    float score=sq(a-b)+sq(a-2.955f)+sq(b-2.955f);
                    if(score<best){best=score;crossbar=i;}
                }
                if(crossbar!=2)std::swap(fitted[crossbar],fitted[2]);
            }
        }
        for(auto& obj:pool)if(obj)retired.push_back(std::move(obj));
        back=stockCost(retired);
        if(missing.empty())tooHeavy=!reclaimHouseStock(after,retired);
    }
};

inline bool validateHouseStock(const HousePlan& plan,Stock& used) {
    for(int i=0;i<6;i++){
        const Stock& parts=plan.stock[i];
        HousePart type=plan.partAt(i);
        if(plan.lost[i]>>houseCount(type))return false;
        int base=plan.baseCount(i);
        if(i==0&&!base)return false;
        int extra=int(parts.size())-base;
        if(extra<0||extra%3||extra>3*houseLimit(type))return false;
        for(int k=0;k<int(parts.size());k++){
            const auto& a=parts[k];
            if(!validArtifact(a))return false;
            if(k<base){
                if(!houseFits(type,*a))return false;
            }else if((k-base)%3==2){
                if(a->item!=Item::Cord||!houseFits(type,*a))return false;
            }else if(!fitsBrush(*a))return false;
        }
        int number=0,usedCount=0;
        for(auto request:houseCost(type))for(int j=0;j<request.count;j++,number++){
            if(plan.lost[i]&(1u<<number)){
                if(request.item==Item::Log&&i!=0)return false;
                continue;
            }
            if(parts[usedCount++]->item!=request.item)return false;
        }
        if(type==HousePart::Door){
            bool bar=plan.fitted(i,Item::Stick)||plan.fitted(i,Item::Stick,1)||plan.fitted(i,Item::Stick,2);
            if(plan.gate(i-1)!=bar||(!bar&&(base!=3||plan.open[i-1])))return false;
        }
        if(!appendStock(used,parts))return false;
    }
    return true;
}

} // namespace sw
