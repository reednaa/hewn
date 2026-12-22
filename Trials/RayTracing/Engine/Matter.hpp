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
struct Mix {
    std::array<Units,Count> amount{};
    Units volume()const{return amount[Sand]+amount[Loam]+amount[Clay]+amount[Gravel];}
    double kg()const{
        double mass=0;
        for(int j=0;j<Count;j++) mass+=amount[j]*density[j];
        return mass/cubicMetre;
    }
    Mix& operator+=(const Mix& b){
        for(int j=0;j<Count;j++) amount[j]+=b.amount[j];
        return *this;
    }
    Mix operator+(const Mix& b)const{Mix m=*this;m+=b;return m;}
    bool operator==(const Mix&)const=default;
    Mix take(Units requested){
        Mix result;
        Units total=volume(),n=std::min(total,requested);
        if(n<=0)return {};
        // Split by proportion, carrying the remainder to the last nonempty constituent.
        for(int i=0;i<Count&&n>0;i++){
            Units available=amount[i];
            Units moved=total==n?available:Units((__int128(n)*available)/total);
            result.amount[i]=moved;
            amount[i]-=moved;
            n-=moved;
            total-=available;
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
        Mix total=loose;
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
        Units b=std::min(subsoil,request-a);
        subsoil-=b;
        moved.amount[Clay]+=b;
        return moved;
    }
    Substance cover()const{return loose.volume()?loose.majority():(top?skin:Clay);}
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
