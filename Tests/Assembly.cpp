#include "Inventory.hpp"
#include "ForageShapes.hpp"
#include <cassert>
#include <cstdio>
#include <cstring>
using namespace sw;

static bool equal(const Mesh& a,const Mesh& b){
    return a.v.size()==b.v.size()&&std::memcmp(a.v.data(),b.v.data(),a.v.size()*sizeof(Vertex))==0;
}
static void finiteMesh(const Mesh& shape){
    assert(!shape.v.empty()&&shape.v.size()%3==0);
    for(auto& v:shape.v)assert(treeparts::finite(shaping::xyz(v)));
}
int main(){
    using enum Item;
    float slow=INFINITY,fast=0,variation=0;
    double worstArea=0;
    for(int trial=0;trial<96;trial++){
        int offset=0;
        auto grow=[&](Item item,int slot){
            return forage::grow(item,specimenId(0x50000u+trial,offset++),slot,false,true);
        };
        auto stone=grow(Stone,0),hammer=grow(Stone,1);
        auto original=stone->shape;
        auto split=shaping::cleave(original,unit(V3{1,.13f,.32f}),.0075f);
        assert(split.ok());
        worstArea=std::max(worstArea,fabs(split.oldArea-split.leftArea-split.rightArea)/split.oldArea);
        assert(worstArea<.0001);
        assert(split.left.v.size()>split.surfaceLeft&&split.right.v.size()>split.surfaceRight);
        Inventory bag;
        assert(bag.put(stone)&&!bag.canCraft(Stone));
        assert(bag.put(hammer)&&bag.craft(Stone));
        assert(equal(stone->shape,original));
        assert(bag.find(hammer->id)->wear>0);
        auto points=bag.of(Stone);
        std::erase_if(points,[&](auto& a){return a->id==hammer->id;});
        assert(points.size()>=2);
        assert(stockGrams(points)==stone->grams&&!bag.put(stone));
        for(auto& fragment:points){
            assert(fragment->parts.empty()&&containsId(fragment,stone->id));
            assert(!bag.put(fragment));
            finiteMesh(fragment->shape);
        }
        auto branch=grow(Stick,0),spring=grow(Stick,1),mate=grow(Stick,2),shaft=grow(Stick,3);
        assert(bag.put(Stock{spring,mate,shaft,branch}));
        for(int k=0;k<4;k++){
            auto a=grow(Fibre,k*2),b=grow(Fibre,k*2+1);
            assert(bag.put(Stock{a,b}));
            assert(bag.craft(Cord));
            auto cord=bag.find(Cord);
            assert(cord->parts[0]==a&&cord->parts[1]==b);
        }
        auto chosen=bag.ingredients(Bow);
        assert(chosen.size()==4&&chosen[0]==spring&&chosen[1]==mate);
        auto bend=workshop::profile(chosen);
        auto other=chosen;
        other[0]=branch;
        auto different=workshop::profile(other);
        auto alt=fabricate(Bow,other);
        auto springMesh=spring->shape;
        int mass=bag.grams();
        assert(bag.craft(Bow));
        auto bow=bag.find(Bow);
        assert(bow->parts==chosen&&!bag.find(spring->id));
        assert(containsId(bow,spring->id)&&containsId(bow,mate->id));
        assert(!equal(alt.front()->shape,bow->shape));
        assert(bow->grams==stockGrams(chosen));
        Mesh bent;
        auto pose=workshop::limbPose(chosen,1,bend.capacity,&bent);
        assert(simd_distance(pose.rest,pose.nock)>.25f);
        finiteMesh(bent);
        assert(equal(spring->shape,springMesh)&&!equal(bent,bow->shape));
        assert(bag.prefer(shaft->id));
        assert(bag.craft(Arrow));
        assert(bag.grams()==mass);
        auto arrows=bag.of(Arrow);
        assert(arrows.size()==3);
        int total=0;
        for(int k=0;k<3;++k){
            auto& arrow=arrows[k];
            finiteMesh(arrow->shape);
            assert(arrow->parts.size()==3);
            assert(arrow->parts[0]->parts.front()==shaft);
            assert(arrow->parts[1]->parts.front()==points[0]);
            assert(arrow->parts[2]->parts.front()->item==Cord);
            assert(containsId(arrow,stone->id));
            assert(arrow->parts[0]->length>=shaft->length*.72f);
            assert(stockGrams(arrow->parts)==arrow->grams);
            total+=arrow->parts[0]->grams;
            auto speed=bend.speed(*arrow,1);
            assert(speed>bend.speed(*arrow,.5f)&&speed>1);
            slow=std::min(slow,speed);fast=std::max(fast,speed);
            variation=std::max(variation,fabsf(speed-different.speed(*arrow,1)));
        }
        assert(total==shaft->grams);
        assert(bag.craft(Axe)&&bag.grams()==mass);
        auto axe=bag.find(Axe);
        assert(axe->parts[0]==branch);
        assert(containsId(axe,stone->id)&&!containsId(axe,hammer->id));
        assert(!bag.put(branch)&&!bag.put(shaft)&&!bag.put(spring));
        assert(!bag.put(axe->parts));
        assert(equal(stone->shape,original));
    }
    assert(variation>1.f);
    printf("96 assemblies and 288 split arrows, %.2f to %.2f m/s. Changing a limb altered speed by up to %.2f m/s. Maximum cut surface error %.8f%%.\n",slow,fast,variation,100*worstArea);
}
