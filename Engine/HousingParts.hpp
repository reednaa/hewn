#pragma once
#include "Inventory.hpp"
#include <bit>

namespace sw {

enum class HousePart : uint8_t { Empty, Deck, Door, Window, Wall, Roof };

// A bill is a set of constraints on candidates. No part can be built,
// rendered, saved or reclaimed using the counts alone.
inline const Cost& houseCost(HousePart part) {
    static const Cost none;
    static const Cost footing{{Item::Log,2},{Item::Stone,4}};
    static const Cost entrance{{Item::Log,3},{Item::Stick,3},{Item::Cord,2},{Item::Fibre,3}};
    static const Cost window{{Item::Log,3},{Item::Stick,2},{Item::Cord,1},{Item::Fibre,5}};
    static const Cost wall{{Item::Log,4},{Item::Cord,2},{Item::Fibre,6}};
    static const Cost roof{{Item::Log,4},{Item::Cord,3},{Item::Fibre,18}};
    switch(part) {
        case HousePart::Deck: return footing;
        case HousePart::Door: return entrance;
        case HousePart::Window: return window;
        case HousePart::Wall: return wall;
        case HousePart::Roof: return roof;
        default: return none;
    }
}
inline const char* houseName(HousePart part) {
    switch(part) {
        case HousePart::Deck: return "Stone footings";
        case HousePart::Door: return "Stick gate";
        case HousePart::Window: return "Window";
        case HousePart::Wall: return "Brush wall";
        case HousePart::Roof: return "Bough roof";
        default: return "Opening";
    }
}
inline const char* weaveName(HousePart part){
    switch(part){
        case HousePart::Door:return "Frame gate";
        case HousePart::Window:return "Frame window";
        case HousePart::Wall:return "Weave wall";
        case HousePart::Roof:return "Thatch roof";
        default:return houseName(part);
    }
}

inline bool fitsLog(HousePart part,const Artifact& piece) {
    if(piece.item!=Item::Log||piece.shape.v.empty()||piece.grams<=0||piece.diameter<=0)return false;
    if(part==HousePart::Deck)
        return piece.length>=.68f&&piece.length<=3.95f&&piece.diameter<=.48f;
    return piece.length>=2.55f&&piece.length<=3.95f&&piece.diameter<=.23f;
}
// A bare shaft is useful for the gate. Only a retained crown can be
// interlaced as brush. A cut from a living tree qualifies by its own leaves.
inline bool fitsBrush(const Artifact& a) {
    if(a.item!=Item::Stick||!a.id||a.grams<=0||a.length<.42f||a.length>2.2f||
       a.diameter<=0||a.diameter>.19f)return false;
    for(const auto& limb:a.shape.limbs){
        if(limb.role!=TreeRole::Foliage||size_t(limb.first)+limb.count>a.shape.v.size())continue;
        for(unsigned k=0;k+2<limb.count;k+=3)
            if((a.shape.v[limb.first+k].attrs&255u)==Leaf)return true;
    }
    return false;
}
inline int houseCount(HousePart part){
    int n=0;
    for(auto s:houseCost(part))n+=s.count;
    return n;
}
inline int houseLimit(HousePart part){
    switch(part) {
        case HousePart::Door:return 1;
        case HousePart::Window:return 2;
        case HousePart::Wall:return 3;
        case HousePart::Roof:return 8;
        default:return 0;
    }
}
inline const Cost& brushCost() {
    static const Cost required{{Item::Stick,2},{Item::Cord,1}};
    return required;
}
inline bool houseFits(HousePart part,const Artifact& piece) {
    if(!piece.id||piece.grams<=0||piece.shape.v.empty()||piece.shape.v.size()%3)return false;
    switch(piece.item) {
        case Item::Log:return fitsLog(part,piece);
        case Item::Stick:return piece.length>=.54f&&piece.length<=1.46f&&piece.diameter>0&&piece.diameter<.12f&&!fitsBrush(piece);
        case Item::Cord:return piece.length>.45f&&piece.flex>.1f;
        case Item::Fibre:return piece.length>.21f;
        case Item::Stone:return piece.diameter>0;
        default:return false;
    }
}

struct HouseRect {
    V2 p{},x{1,0},z{0,1};
    float w{},d{};
    bool touches(V2 q,float radius=0)const {
        float dx=std::max(0.f,fabsf(simd_dot(q-p,x))-w);
        float dz=std::max(0.f,fabsf(simd_dot(q-p,z))-d);
        return dx*dx+dz*dz<=radius*radius;
    }
    bool overlaps(const HouseRect& b)const {
        for(V2 n:{x,z,b.x,b.z}){
            float aSpan=w*fabsf(simd_dot(x,n))+d*fabsf(simd_dot(z,n));
            float bSpan=b.w*fabsf(simd_dot(b.x,n))+b.d*fabsf(simd_dot(b.z,n));
            if(fabsf(simd_dot(p-b.p,n))>=aSpan+bSpan)return false;
        }
        return true;
    }
};

struct HousePlan {
    static constexpr float radius=1.22f, eave=2.08f, overhang=.68f;
    static constexpr float doorHalf=.475f, bodyRadius=.198f;
    V2 center{};
    float level{},angle{};
    std::array<float,4> ground{};
    std::array<HousePart,4> panels{};
    std::array<bool,4> open{};
    bool roof=false;
    int gable=0;
    // Floor, four sides, then roof. Every piece remains an immutable, actual
    // object, down to any attached twigs or cut marks carried in its mesh.
    std::array<Stock,6> stock{};
    // Depleted sockets in the original bill. Only present specimens remain
    // in stock. Removed ones live in the world exactly once.
    std::array<uint32_t,6> lost{};
    int baseCount(int slot)const {
        return houseCount(partAt(slot))-std::popcount(lost[slot]);
    }
    int ordinal(int slot,int index)const {
        for(int k=0;k<houseCount(partAt(slot));k++)
            if(!(lost[slot]&(1u<<k))&&index--==0)return k;
        return -1;
    }
    const Artifact* fitted(int slot,Item item,int nth=0)const{
        int k=0;
        for(auto stack:houseCost(partAt(slot))){
            if(stack.item==item){
                if(nth>=stack.count)return nullptr;
                k+=nth;
                if(lost[slot]&(1u<<k))return nullptr;
                int index=k-std::popcount(lost[slot]&((1u<<k)-1));
                return stock[slot][index].get();
            }
            k+=stack.count;
        }
        return nullptr;
    }
    bool gate(int side) const {
        return panels[side]==HousePart::Door&&fitted(side+1,Item::Cord);
    }

    V2 front(int side=0)const {
        V2 n{-sinf(angle),cosf(angle)};
        switch(side&3){
            case 0:return n;
            case 1:return {n.y,-n.x};
            case 2:return -n;
            default:return {-n.y,n.x};
        }
    }
    V2 right(int side=0)const {return front(side+1);}
    V2 local(V2 at,int side=0)const {
        return {simd_dot(at-center,right(side)),simd_dot(at-center,front(side))};
    }
    V2 world(float x,float z,int side=0)const {return center+right(side)*x+front(side)*z;}
    V2 post(int side)const {return world(radius-.10f,radius-.10f,side);}
    // Grade for attachments between the four measured post sites. Feet and
    // dropped objects still use the actual terrain and assembly triangles.
    float grade(V2 p)const {
        auto q=local(p)/(radius-.10f);
        float x=.5f*(q.x+1),z=.5f*(q.y+1);
        float mid=.25f*(ground[0]+ground[1]+ground[2]+ground[3]);
        return blend(blend(ground[2],ground[1],x),blend(ground[3],ground[0],x),z)
               +(level-mid)*saturate(1-q.x*q.x)*saturate(1-q.y*q.y);
    }

    int panelCount()const {
        int n=0;
        for(auto p:panels)n+=p!=HousePart::Empty;
        return n;
    }
    bool hasDoor()const {
        return std::find(panels.begin(),panels.end(),HousePart::Door)!=panels.end();
    }
    int nearestSide(V2 at)const {
        auto q=local(at);
        return fabsf(q.x)>fabsf(q.y)?(q.x>0?1:3):(q.y>0?0:2);
    }
    // Opposing frames hold the roof beams. The remaining
    // sides can be added later, or kept open while working under cover.
    bool supportsRoof()const {
        auto pane=[&](int i){return panels[i]!=HousePart::Empty;};
        return (pane(0)&&pane(2))||(pane(1)&&pane(3));
    }
    bool bearsRoof(int side)const {
        bool across=panels[gable]!=HousePart::Empty&&panels[gable+2]!=HousePart::Empty;
        int bearingAxis=across?gable:1-gable;
        return roof&&(side&1)==bearingAxis;
    }
    bool complete()const {return roof&&hasDoor()&&panelCount()==4;}
    HouseRect footprint(float extra=0)const {
        return {center,right(),front(),radius+extra,radius+extra};
    }
    bool contains(V2 p,float margin=0)const {
        return simd_length_squared(p-center)<=sq(1.74f+margin)&&footprint().touches(p,margin);
    }
    static int index(HousePart part,int side) {
        return part==HousePart::Deck?0:part==HousePart::Roof?5:side+1;
    }
    HousePart partAt(int index)const {
        return !index?HousePart::Deck:index==5?(roof?HousePart::Roof:HousePart::Empty):panels[index-1];
    }
    // After the structural members, each group is a pair of full boughs
    // and the cord that binds them. The order is also the removal order.
    int courses(int slot)const {
        if(slot<1||slot>5)return 0;
        return std::max(0,(int(stock[slot].size())-baseCount(slot))/3);
    }
    float swing(int side)const {
        float length=0;
        for(const auto& a:stock[side+1])if(a->item==Item::Stick&&!fitsBrush(*a))length=std::max(length,a->length);
        return length;
    }
};

struct House {
    HousePlan plan;
    // Only release terrain anchors owned by this building.
    std::vector<int> footing;
};

} // namespace sw
