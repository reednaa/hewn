#pragma once
#include "Assembly.hpp"
#include "Pockets.hpp"

namespace sw {
struct Pattern {
    Item item;
    int yield;
    Cost inputs;
    const char* action;
    // Tools remain available after use. Flaking needs a second stone to strike with.
    Item tool = Item::Count;
};
inline const std::vector<Pattern> recipes{
    {Item::Stone, 0, {{Item::Stone,1}}, "Strike two stones, keep one", Item::Stone},
    {Item::Cord, 1, {{Item::Fibre,2}}, "Twist two fibres into cord"},
    {Item::Axe, 1, {{Item::Stick,1},{Item::Stone,2},{Item::Cord,1}}, "Bind a stone edge to make an axe"},
    {Item::Pick, 1, {{Item::Stick,2},{Item::Stone,3},{Item::Cord,2}}, "Lash a pointed head to make a pick"},
    {Item::Spade, 1, {{Item::Stick,2},{Item::Stone,2},{Item::Cord,2}}, "Bind a broad edge to make a spade"},
    {Item::Bow, 1, {{Item::Stick,2},{Item::Cord,2}}, "String a bow from two springy sticks"},
    {Item::Arrow, 3, {{Item::Stick,1},{Item::Stone,1},{Item::Cord,1}}, "Split a stick for three stone arrows"},
    {Item::Pack, 1, {{Item::Stick,2},{Item::Fibre,6},{Item::Cord,2}}, "Weave a frame pack for more room"}
};
inline const Pattern* recipeFor(Item item) {
    for (const auto& r : recipes) if (r.item == item) return &r;
    return nullptr;
}

namespace shaftFit {
struct Span {
    float lo=INFINITY,hi=-INFINITY;
    void add(float x) {lo=std::min(lo,x);hi=std::max(hi,x);}
    bool crosses(float guide) const {return lo< -guide&&hi>guide;}
};

// Both clipping planes must stay inside the actual wooden rings from one
// end of the shaft to the other. A wide fork alone cannot supply that wood.
// Read each ring's projection, including the cut surfaces on severed limbs.
inline const char* check(const Artifact& stick) {
    const auto& m=stick.shape;
    if (m.limbs.empty()||stick.diameter<=0) return "Select a whole branch for shafts";
    int end=0;
    float guide=shaftCutRatio*stick.diameter;
    for (int i=0;i<int(m.limbs.size());i++) {
        const auto& l=m.limbs[i];
        if (size_t(l.first)+l.count>m.v.size()) return "Select an intact branch";
        if (!i||(l.parent==end&&l.role==TreeRole::Extension)) {
            end=i;
            V3 axis=unit(l.b-l.a);
            Span start,tip;
            for (size_t k=l.first;k<size_t(l.first)+l.count;k++) {
                V3 p=shaping::xyz(m.v[k]);
                if (fabsf(simd_dot(p-l.a,axis))<.00003f) start.add(p.x);
                if (fabsf(simd_dot(p-l.b,axis))<.00003f) tip.add(p.x);
            }
            if (!start.crosses(guide)||!tip.crosses(guide))
                return "Choose straighter wood for shafts";
        } else {
            // A side twig which enters a strip only *after* leaving its
            // parent would form a separate floating fragment in that strip.
            if (l.parent<0||l.parent>=i) return "Select an intact branch";
            auto& parent=m.limbs[l.parent];
            float x=blend(parent.a.x,parent.b.x,l.attach);
            float radius=blend(parent.r0,parent.r1,l.attach);
            if (radius>fabsf(x)+guide) continue;
            Span side;
            for (size_t k=l.first;k<size_t(l.first)+l.count;k++) side.add(m.v[k].x);
            if ((side.lo< -guide&&x-radius>=-guide)||(side.hi>guide&&x+radius<=guide)||
                (side.lo<guide&&side.hi>-guide&&fabsf(x)-radius>=guide))
                return "Choose a stick with shorter forks";
        }
    }
    return nullptr;
}
}

// The stock order is the selection order, including after a save and reload.
// There are no mutable counts. Every transfer moves the chosen physical objects.
namespace archive {template<bool>struct Archive;}
class Inventory {
    // A hand-arranged pack can fit when first-fit insertion would fail.
    // The archive validates its saved layout immediately after the stock.
    template<bool> friend struct archive::Archive;
    Stock carried;
    ArtifactRef external;
    static int supported(const Artifact& pack){
        // Model the smaller of sling volume and strap tensile capacity.
        float straps=0,width=0;
        for(auto& part:pack.parts){
            if(part->item==Item::Cord)straps+=sq(part->diameter)*1.6e6f*(1-saturate(part->wear/pi));
            if(part->item==Item::Fibre)width=std::max(width,std::min(.37f,part->length*.75f));
        }
        float volume=width*pack.length*.21f;
        return handCapacity+int(std::min({float(packCapacity-handCapacity),straps*1000/9.81f,volume*460000}));
    }
    static bool fits(const Stock& objects) {
        int packs=stockCount(objects,Item::Pack);
        int limit=handCapacity;
        for(auto& p:objects)if(p->item==Item::Pack)limit=supported(*p);
        return packs<=1 && stockMilligrams(objects)<=int64_t(limit)*1000;
    }
    Stock available() const {
        Stock all;
        all.reserve(carried.size()+bool(external));
        if (external) all.push_back(external);
        all.insert(all.end(),carried.begin(),carried.end());
        return all;
    }
    // Inspect the exact chosen specimens. A failed fit does not alter the
    // order or silently consume a different branch.
    const char* fitError(Item item) const {
        if (item==Item::Arrow) {
            for (auto key:{Item::Stick,Item::Stone,Item::Cord}) {
                auto a=find(key);
                if (a&&a->grams<3) return "Choose heavier stock to split three ways";
            }
            if (auto a=find(Item::Stick)) return shaftFit::check(*a);
        }
        if (item==Item::Axe||item==Item::Pick||item==Item::Spade||item==Item::Bow) {
            float overlap=item==Item::Axe?.062f:item==Item::Bow?.105f:.13f;
            int need=item==Item::Axe?1:2;
            for (auto& a:carried) if (a->item==Item::Stick) {
                if (a->length<=overlap) return "Choose a longer stick for binding";
                if (!--need) break;
            }
        }
        return nullptr;
    }
public:
    Pockets pockets;
    std::array<uint64_t,4> shortcuts{};
    void arrange(){
        pockets.sync(carried,external);
        pockets.packing.reconcile(carried);
        for(auto& id:shortcuts)if(id&&(!find(id)||find(id)==external))id=0;
    }
    void pin(int index,uint64_t id){
        if(index<0||index>=int(shortcuts.size())||(id&&(!find(id)||find(id)==external)))return;
        for(auto& other:shortcuts)if(other==id)other=0;
        shortcuts[index]=id;
    }
    static constexpr int handCapacity=8000,packCapacity=26000;
    bool operator==(const Inventory& other) const {
        if (carried.size()!=other.carried.size()||bool(external)!=bool(other.external)) return false;
        if (external&&external->id!=other.external->id) return false;
        for (size_t i=0;i<carried.size();++i)
            if (carried[i]->id!=other.carried[i]->id) return false;
        return true;
    }
    const Stock& stock() const {return carried;}
    ArtifactRef hauled() const {return external;}
    int grams() const {return stockGrams(carried);}
    int capacity() const {auto pack=find(Item::Pack);return pack?supported(*pack):handCapacity;}
    int count(Item item) const {
        return stockCount(carried,item)+int(external&&external->item==item);
    }
    bool has(Item item,int n=1) const {
        return validItem(item)&&n>=0&&count(item)>=n;
    }
    bool has(const Cost& cost) const {
        std::array<int,itemCount> counts{};
        if (external) ++counts[int(external->item)];
        for (auto& a:carried) ++counts[int(a->item)];
        for (auto s:cost) {
            if (!validItem(s.item)||s.count<0||s.count>counts[int(s.item)]) return false;
            counts[int(s.item)]-=s.count;
        }
        return true;
    }
    Stock of(Item item) const {
        Stock objects;
        if (external&&external->item==item) objects.push_back(external);
        for (auto& a:carried) if (a->item==item) objects.push_back(a);
        return objects;
    }
    ArtifactRef find(Item item) const {
        if (external&&external->item==item) return external;
        for (auto& a:carried) if (a->item==item) return a;
        return {};
    }
    ArtifactRef find(uint64_t id) const {
        if (external&&external->id==id) return external;
        for (auto& a:carried) if (a->id==id) return a;
        return {};
    }
    // Replace an immutable snapshot after a material loss in place. This
    // keeps selection and identity intact even with two axes in the pack.
    bool updateTool(const ArtifactRef& before,const ArtifactRef& after){
        if(!before||!validArtifact(after)||after->id!=before->id||
           after->item!=before->item||after->milligrams()>before->milligrams())return false;
        auto it=std::find(carried.begin(),carried.end(),before);
        if(it==carried.end())return false;
        if(before->shape.v.size()!=after->shape.v.size()){
            auto next=carried;next[it-carried.begin()]=after;
            if(!pockets.packing.reconcile(next))return false;
        }
        *it=after;
        return true;
    }
    bool prefer(uint64_t id) {
        if (external&&external->id==id) return true;
        for (auto it=carried.begin();it!=carried.end();++it) if ((*it)->id==id) {
            std::rotate(carried.begin(),it,it+1);
            return true;
        }
        return false;
    }

    // An unworn pack has no effect on carried weight. The candidate must
    // already contain it for the higher limit to apply, even on a bulk transfer.
    bool canPut(const ArtifactRef& a) const {
        auto copy=*this;
        return copy.put(a);
    }
    bool put(ArtifactRef a) {
        if (!validArtifact(a)||(external&&overlaps(external,a))) return false;
        if (a->item==Item::Pack&&has(Item::Pack)) return false;
        int limit=a->item==Item::Pack?supported(*a):capacity();
        if (a->milligrams()>int64_t(limit)*1000-stockMilligrams(carried)) return false;
        for (auto& b:carried) if (overlaps(a,b)) return false;
        if(a->item==Item::Pack){
            Stock next=carried;next.push_back(a);
            if(!pockets.packing.reconcile(next))return false;
        }else if(!pockets.packing.place(*a))return false;
        carried.push_back(std::move(a));
        return true;
    }
    bool put(const Stock& objects) {
        if (objects.empty()) return true;
        if (external) for (auto& a:objects) if (overlaps(a,external)) return false;
        Stock next=carried;
        if (!appendStock(next,objects)||!fits(next)||!pockets.packing.reconcile(next)) return false;
        carried.swap(next);
        return true;
    }
    bool canPut(const Stock& objects) const {
        Inventory copy=*this;
        return copy.put(objects);
    }

    // One timber section can be pulled alongside the player. Builders see it
    // first. Only the physically carried objects contribute to pack weight.
    bool haul(ArtifactRef a) {
        if (external||!validArtifact(a)||a->item!=Item::Log) return false;
        for (auto& b:carried) if (overlaps(a,b)) return false;
        external=std::move(a);
        return true;
    }
    bool releaseHaul(Stock& out) {
        if (!external||!appendStock(out,Stock{external})) return false;
        external.reset();
        return true;
    }
    bool takeId(uint64_t id,ArtifactRef& out) {
        if (external&&external->id==id) {
            out=std::move(external);
            return true;
        }
        for (auto it=carried.begin();it!=carried.end();++it) if ((*it)->id==id) {
            if ((*it)->item==Item::Pack&&stockMilligrams(carried)-(*it)->milligrams()>handCapacity*1000LL) return false;
            if((*it)->item==Item::Pack){
                auto rest=carried;rest.erase(rest.begin()+(it-carried.begin()));
                if(!pockets.packing.reconcile(rest))return false;
            }
            out=*it;
            carried.erase(it);
            std::erase_if(pockets.packing.entries,[&](auto& row){return row.id==id;});
            return true;
        }
        return false;
    }
    bool extract(const Cost& cost,Stock& out) {
        Stock selected,rest;
        if (!splitStock(available(),cost,selected,rest)) return false;
        bool stillHauling=external&&!rest.empty()&&rest.front()==external;
        if (stillHauling) rest.erase(rest.begin());
        auto packing=pockets.packing;
        if (!fits(rest)||!packing.reconcile(rest)||!appendStock(out,selected)) return false;
        pockets.packing=std::move(packing);
        if (!stillHauling) external.reset();
        carried.swap(rest);
        return true;
    }

    Stock ingredients(Item item,bool manual=false) const {
        auto* recipe=recipeFor(item);
        if (!recipe) return {};
        Stock selected,unused;
        auto all=available();
        // A guide prefers broad stock for knapping, smaller pieces for mounting.
        if(!manual)std::stable_partition(all.begin(),all.end(),[&](const auto& a){
            return a->item!=Item::Stone || (a->ancestors.empty()==(item==Item::Stone));
        });
        if (!splitStock(all,recipe->inputs,selected,unused)) return {};
        return selected;
    }
    bool exchange(const Stock& inputs,const Stock& results) {
        if(stockMilligrams(inputs)!=stockMilligrams(results))return false;
        auto next=*this;
        for(auto& a:inputs){
            ArtifactRef old;
            if(!a||!next.takeId(a->id,old)||old!=a)return false;
        }
        if(!next.put(results))return false;
        *this=std::move(next);
        return true;
    }
    bool canCraft(Item item) const {return reason(item).empty();}
    bool craft(Item item,bool manual=false) {
        if (!reason(item,manual).empty()) return false;
        Stock inputs=ingredients(item,manual),products;
        if(inputs.empty())return false;
        if(item==Item::Stone){
            auto available=of(Item::Stone);
            ArtifactRef hammer;
            for(auto& p:available)if(p!=inputs[0]&&(!hammer||p->milligrams()>hammer->milligrams()))hammer=p;
            if(!hammer)return false;
            auto original=hammer;
            products=work::knap(inputs.front(),hammer);
            Inventory next=*this;
            if(products.empty()||!next.updateTool(original,hammer)||!next.exchange(inputs,products))return false;
            next.prefer(products.front()->id);*this=std::move(next);return true;
        }else products=fabricate(item,inputs);
        if(products.empty()||!exchange(inputs,products))return false;
        prefer(products.front()->id);
        return true;
    }
    std::string reason(Item item,bool manual=false) const {
        const auto* r=recipeFor(item);
        if (!r) return "Gather this in the world";
        if (item==Item::Pack&&has(item)) return "Frame pack already worn";
        for (auto s:r->inputs) {
            int missing=s.count+(s.item==r->tool)-count(s.item);
            if (missing>0) {
                if (s.item==r->tool&&has(s.item)) return "Keep a second stone for striking";
                return "Need "+std::to_string(missing)+" more "+itemLabel(s.item,missing);
            }
        }
        if(item!=Item::Stone){
            for(auto& part:ingredients(item,manual))if(part->item==Item::Stone&&
                (part->milligrams()<3000||part->length<.01f||part->wear>=2.f))
                return "Select a larger usable stone edge";
        }
        if (auto issue=fitError(item)) return issue;
        return {};
    }
};
}
