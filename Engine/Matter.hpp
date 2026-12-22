#pragma once
#include "Mesh.hpp"
#include <cassert>

namespace sw {
// A volume unit is a cubic millimetre of bulk material. Each component keeps its
// own fixed density. Transfer the integer component counts, never rounded mass.
using Units=int64_t;
constexpr double cubicMetre=1.0e9;
constexpr Units litre=1000000;
enum Substance { Sand, Loam, Clay, Gravel, Count };
constexpr std::array<double,Count> density{1580.,1250.,1720.,1840.};
constexpr std::array<C,Count> fresh{0xeeb466,0x985531,0xb55c3a,0xa68b75};
// An interval is a continuous portion of the original soil horizon.
// Source cell, substance and the two limits distinguish even equal grains.
// Only disturbed volumes need explicit intervals. Undisturbed horizons are
// represented by the remaining contiguous part of their original column.
struct Portion {
    uint32_t start=0,count=0;
    uint32_t source=0;
    uint8_t kind=0;
    bool operator==(const Portion&)const=default;
};
static_assert(sizeof(Portion)==16);
struct Mix {
    std::array<Units,Count> amount{};
    std::vector<Portion> portions;
    void remember(Portion p){
        if(!p.count)return;
        if(!portions.empty()){
            auto& last=portions.back();
            if(last.source==p.source&&last.kind==p.kind){
                if(last.start+last.count==p.start){last.count+=p.count;return;}
                if(p.start+p.count==last.start){last.start=p.start;last.count+=p.count;return;}
            }
        }
        portions.push_back(p);
    }
    bool accounted()const{
        std::array<Units,Count> totals{};
        for(auto p:portions){
            if(p.kind>=Count||!p.count)return false;
            totals[p.kind]+=p.count;
        }
        return totals==amount;
    }
    Units volume()const{return amount[Sand]+amount[Loam]+amount[Clay]+amount[Gravel];}
    double kg()const{
        double mass=0;
        for(int j=0;j<Count;j++) mass+=amount[j]*density[j];
        return mass/cubicMetre;
    }
    Mix& operator+=(const Mix& b){
        for(int j=0;j<Count;j++) amount[j]+=b.amount[j];
        for(auto p:b.portions)remember(p);
        return *this;
    }
    Mix operator+(const Mix& b)const{Mix m=*this;m+=b;return m;}
    // Equality here compares measured component totals. The full spatial
    // partition is checked independently by the soil audit.
    bool operator==(const Mix& other)const{return amount==other.amount;}
    Mix take(Units requested){
        Mix result;
        Units total=volume(),n=std::min(total,requested);
        if(n<=0)return {};
        if(n==total){
            result.amount=amount;amount={};
            result.portions.swap(portions);
            return result;
        }
        // Split by proportion, carrying the remainder to the last nonempty constituent.
        for(int i=0;i<Count&&n>0;i++){
            Units available=amount[i];
            Units moved=total==n?available:Units((__int128(n)*available)/total);
            result.amount[i]=moved;
            amount[i]-=moved;
            n-=moved;
            total-=available;
        }
        // Take the last exposed intervals first. At most one interval per
        // substance is split, even when several stones share a clod.
        if(!portions.empty()){
            auto left=result.amount;
            for(size_t i=portions.size();i>0;--i){
                auto& layer=portions[i-1];
                auto& need=left[layer.kind];
                if(!need)continue;
                uint32_t moved=uint32_t(std::min(need,Units(layer.count)));
                need-=moved;layer.count-=moved;
                result.remember({layer.start+layer.count,moved,layer.source,layer.kind});
            }
            std::erase_if(portions,[](auto& part){return !part.count;});
        }
        return result;
    }
    C tint()const{
        V3 color{0,0,0};
        for(int i=0;i<Count;i++)color+=rgb(fresh[i])*float(amount[i]);
        return hex(color/float(std::max(Units(1),volume())));
    }
    Substance majority()const{
        return Substance(std::max_element(amount.begin(),amount.end())-amount.begin());
    }
};
struct Column {
    // Bedrock is outside the model. Initially the lower horizon is clay.
    Units subsoil=0,top=0,initial=0;
    Mix loose;
    Substance skin=Sand;
    uint32_t source=0;
    float area=0,base=0,moisture=0,relief=0;
    V2 site{};
    C color=0;
    int start=0,count=0;
    bool fixed=false;
    Units volume()const{return subsoil+top+loose.volume();}
    float metres(Units v)const{return float(v/(cubicMetre*area));}
    Units units(float h)const{return llround(h*area*cubicMetre);}
    float offset()const{return metres(volume()-initial);}
    float elevation()const{return base+offset();}
    Mix inventory()const{
        Mix total;
        total.amount=loose.amount;
        total.amount[skin]+=top;
        total.amount[Clay]+=subsoil;
        return total;
    }
    Mix extract(Units request){
        if(fixed||request<=0)return {};
        Mix moved=loose.take(request);
        request-=moved.volume();
        Units a=std::min(top,request);
        top-=a;
        moved.amount[skin]+=a;
        moved.remember({uint32_t(top),uint32_t(a),source,uint8_t(skin)});
        Units b=std::min(subsoil,request-a);
        subsoil-=b;
        moved.amount[Clay]+=b;
        moved.remember({uint32_t(subsoil),uint32_t(b),source,uint8_t(Clay)});
        return moved;
    }
    Substance cover()const{return loose.volume()?loose.majority():(top?skin:Clay);}
    // The exposed material can be a loose mixture, the native skin or
    // a clay horizon. Compacted layers have a fixed depth scale and
    // strength variation tied to the source column, independent of hits.
    struct Layer { Units amount;float pressure; };
    Layer bearing()const{
        constexpr float dry[Count]={41000,54000,82500,193000};
        float wet=1-.41f*moisture;
        if(auto n=loose.volume()){
            double sum=0;
            for(int k=0;k<Count;k++)sum+=double(loose.amount[k])*dry[k];
            return {n,float(sum/n)*wet*.43f};
        }
        auto kind=top?skin:Clay;
        constexpr float thickness[Count]={.003f,.012f,.009f,.021f};
        constexpr float scatter[Count]={.06f,.22f,.16f,.33f};
        Units left=top?top:subsoil;
        if(!left)return {0,0};
        Units step=std::max<Units>(1,units(thickness[kind]));
        Units row=(left-1)/step;
        float bond=1+scatter[kind]*(2*random2(int(row),kind,source)-1);
        return {left-row*step,dry[kind]*wet*bond};
    }
    float repose()const{
        // Higher slopes persist in cohesive material. Loose grains flow first.
        constexpr std::array<float,Count> dry{.61f,.82f,1.18f,.74f};
        return dry[cover()]+.33f*moisture+(loose.volume()?0.f:.18f);
    }
    C albedo()const{
        C tint=mixColor(fresh[Clay],color,smooth(0,.018f,metres(top)));
        tint=mixColor(tint,loose.tint(),smooth(0,.006f,metres(loose.volume())));
        float disturbed=smooth(0,.034f,fabsf(offset()));
        float light=1.f+relief*.14f;
        return shade(tint,light*(1.f-disturbed*(.06f+.21f*moisture)));
    }
};
}
