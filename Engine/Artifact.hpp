#pragma once
#include "Mesh.hpp"
#include <algorithm>
#include <memory>
#include <array>
#include <cstdint>
#include <limits>
#include <string>
#include <vector>

namespace sw {

enum class Item : uint8_t {
    Stick, Log, Stone, Assembly, Fibre, Cord, Bow, Arrow, Axe, Pick, Spade, Pack, Count
};
inline constexpr int itemCount = int(Item::Count);
// The shaft guides are measured either side of the original branch axis.
inline constexpr float shaftCutRatio=.147f;

struct Stack {
    Item item = Item::Count;
    int count = 0;
    bool operator==(const Stack&) const = default;
};
using Cost = std::vector<Stack>;

inline constexpr std::array<const char*,itemCount> itemNames{
    "Stick","Log","Stone","Assembly","Fibre","Cord",
    "Bow","Arrow","Axe","Pick","Spade","Pack"
};
inline constexpr bool validItem(Item item) { return int(item) < itemCount; }
inline constexpr const char* itemName(Item item) {
    return validItem(item) ? itemNames[int(item)] : "Hands";
}
inline std::string itemLabel(Item item,int count) {
    std::string name=itemName(item);
    if (count!=1 && item!=Item::Fibre && item!=Item::Cord && validItem(item)) name+='s';
    return name;
}

struct Artifact;
using ArtifactRef=std::shared_ptr<const Artifact>;
using Stock=std::vector<ArtifactRef>;

// Keep a flake's original geometry in its own coordinates. Reworking the
// edge changes only the exposed atoms. Disassembling a tool returns this
// same flake with its lost atoms and any partially cracked bonds.
struct MineralState {
    struct Crack {int atom;float joules;};
    Mesh original;
    int initialMg=0;
    bool legacy=false;
    std::vector<int> removed;
    std::vector<Crack> cracks;
};
// Artifact references are immutable snapshots. The origin is at the midpoint. +Y follows
// the length, +X points right and +Z points toward the viewer. Curve is the
// signed midpoint displacement in metres. Flex ranges from 0 (stiff) to 1.
struct Artifact {
    // Material fractions are measured in milligrams, independent of the name.
    struct Composition {
        int64_t ore=0,iron=0,carbon=0,slag=0;
        float temperature=20;
        bool valid(int64_t mass)const{
            for(auto n:{ore,iron,carbon,slag})if(n<0||n>mass)return false;
            return ore+iron+carbon+slag<=mass&&temperature>=0&&temperature<=2500;
        }
    } matter;
    std::string name;
    uint64_t id=0;
    Item item=Item::Count;
    int grams=0;
    uint32_t seed=0;
    // Locate recentered fragments in their original material field.
    uint32_t cellSeed=0;
    V3 cellOrigin{},damageNormal{};
    float length=0,diameter=0,flex=0,curve=0;
    Mesh shape;
    Stock parts;
    int extraMg=0;
    std::shared_ptr<const MineralState> mineralState;
    // Provenance is independent from the objects owned by a joint.
    std::vector<uint64_t> ancestors;
    uint64_t mineralOrigin=0;
    std::vector<int> sourceCells;
    float wear=0, damageWork=0;
    V3 grip{},anchor{},offset{},angles{};
    float jointLimit=0, jointLoad=0;
    int depth()const{
        int n=0;
        for(auto& part:parts)n=std::max(n,part->depth()+1);
        return n;
    }
    int64_t milligrams()const{return int64_t(grams)*1000+extraMg;}
    void setMass(int64_t value){grams=int(value/1000);extraMg=int(value%1000);}
    const Mesh& original()const{return mineralState?mineralState->original:shape;}
    int edgeLoss()const{
        if(mineralState)return int(mineralState->initialMg-milligrams());
        int loss=0;
        for(auto& part:parts)if(part->item==Item::Stone||part->item==Item::Assembly)loss+=part->edgeLoss();
        return loss;
    }
};

// Split each constituent in sequence from the unassigned mass. Rounding the
// cumulative share keeps both products bounded by their own measured weights.
inline Artifact::Composition partition(Artifact::Composition& left,int64_t mass,int64_t take){
    Artifact::Composition part;
    part.temperature=left.temperature;
    for(auto field:{&Artifact::Composition::ore,&Artifact::Composition::iron,
                    &Artifact::Composition::carbon,&Artifact::Composition::slag}){
        auto amount=left.*field;
        auto share=mass?int64_t(llround(double(take)*amount/mass)):0;
        part.*field=share;left.*field-=share;mass-=amount;take-=share;
    }
    return part;
}
inline std::string specimenName(const Artifact& a){
    if(!a.name.empty())return a.name;
    if(a.matter.iron)return a.matter.temperature>=640?"Hot iron":"Iron";
    if(a.matter.ore)return "Iron ore";
    if(a.matter.carbon)return "Charcoal";
    if(a.matter.slag)return "Slag";
    if(a.item==Item::Assembly&&a.parts.size()>1&&a.parts[1]->item==Item::Stone)
        return a.parts[1]->matter.iron?"Mounted iron":"Mounted stone";
    return itemName(a.item);
}

// Deterministic child identities. The same split of the same parent after a
// reload gets the same identity. The seed for a surface is separate.
inline uint64_t specimenId(uint64_t origin,uint32_t split) {
    uint64_t x=origin+0x9e3779b97f4a7c15ULL*(uint64_t(split)+1);
    x=(x^(x>>30))*0xbf58476d1ce4e5b9ULL;
    x=(x^(x>>27))*0x94d049bb133111ebULL;
    x^=x>>31;
    return x?x:1;
}

inline bool validArtifact(const ArtifactRef& a) {
    return a && a->id && validItem(a->item) && a->matter.valid(a->milligrams()) && a->grams>=0 && a->milligrams()>0 && a->extraMg>=0 && a->extraMg<1000 &&
           !a->shape.v.empty() && a->shape.v.size()%3==0 &&
           std::isfinite(a->length) && a->length>=0 &&
           std::isfinite(a->diameter) && a->diameter>=0 &&
           std::isfinite(a->curve) && std::isfinite(a->flex);
}
inline int64_t stockMilligrams(const Stock& objects) {
    int64_t total=0;
    for(const auto& a:objects){
        if(!a||a->grams<0||a->milligrams()<=0||a->extraMg<0||a->extraMg>=1000)return INT64_MAX;
        if(INT64_MAX-total<a->milligrams())return INT64_MAX;
        total+=a->milligrams();
    }
    return total;
}
inline int stockGrams(const Stock& objects) {
    return int(std::min<int64_t>(INT32_MAX,stockMilligrams(objects)/1000));
}
inline int stockCount(const Stock& objects,Item item) {
    return int(std::count_if(objects.begin(),objects.end(),[&](const auto& a){
        return a&&a->item==item;
    }));
}
inline Cost stockCost(const Stock& objects) {
    std::array<int,itemCount> counts{};
    for (const auto& a:objects) if (a&&validItem(a->item)) ++counts[int(a->item)];
    Cost summary;
    for (int i=0;i<itemCount;i++) if (counts[i]) summary.push_back({Item(i),counts[i]});
    return summary;
}
inline bool containsId(const ArtifactRef& a,uint64_t id) {
    if (!a) return false;
    if (a->id==id || std::find(a->ancestors.begin(),a->ancestors.end(),id)!=a->ancestors.end()) return true;
    for (const auto& part:a->parts) if (containsId(part,id)) return true;
    return false;
}
inline bool overlaps(const ArtifactRef& a,const ArtifactRef& b) {
    return !a||!b||containsId(a,b->id)||containsId(b,a->id);
}

// Refuse duplicate identities and direct re-use of a constituent alongside
// its assembly. Siblings cut from the same original have their own identities.
inline bool appendStock(Stock& destination,const Stock& added) {
    for (size_t i=0;i<added.size();i++) {
        const auto& a=added[i];
        if (!validArtifact(a)) return false;
        for (const auto& b:destination) if (overlaps(a,b)) return false;
        for (size_t j=0;j<i;j++) if (overlaps(a,added[j])) return false;
    }
    if (!added.empty()) destination.insert(destination.end(),added.begin(),added.end());
    return true;
}

// Extract in recipe order, keeping the current preference order for each
// ingredient. Both outputs remain untouched if any requirement is unmet.
inline bool splitStock(const Stock& source,const Cost& cost,Stock& take,Stock& keep) {
    if (&take==&keep) return false;
    Stock selected,remainder;
    std::vector<uint8_t> used(source.size());
    for (auto s:cost) {
        if (!validItem(s.item)||s.count<0||size_t(s.count)>source.size()) return false;
        for (size_t i=0;i<source.size()&&s.count;i++) {
            if (used[i]||!source[i]||source[i]->item!=s.item) continue;
            used[i]=1;
            selected.push_back(source[i]);
            --s.count;
        }
        if (s.count) return false;
    }
    remainder.reserve(source.size()-selected.size());
    for (size_t i=0;i<source.size();i++) if (!used[i]) remainder.push_back(source[i]);
    take=std::move(selected);
    keep=std::move(remainder);
    return true;
}
}
