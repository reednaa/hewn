#include "WoodGrid.hpp"
#include <cassert>
#include <chrono>
#include <cstdio>

using namespace sw;

// Stream complete transverse rows. The compiler barrier keeps every output
// byte observable without charging a scalar checksum to the timed kernel.
static unsigned stream(const WoodField& field,uint8_t* out,int rounds){
    unsigned sum=0;
    for(int r=0;r<rounds;r++)for(int j=0;j<int(field.rows.size());j++){
        field.layer(j,out);
        __asm__ volatile("" : : "r"(out) : "memory");
        sum+=out[(r*997+j*83)%field.stride];
    }
    return sum;
}

int main(){
    constexpr int width=49,rows=342,rounds=16;
    auto profile=std::make_shared<WoodProfile>(1.368f,.093f,.038f,10,width,rows,width,.004f);
    for(bool bonds:{false,true}){
        WoodField field(profile,bonds);
        uint8_t out[width*width];
        for(int j=9;j<90;j+=2)field.set(j*field.stride+1234,0);
        field.mask(2,329);
        for(int j=0;j<rows;j++){
            field.layer(j,out);
            for(int k=0;k<field.stride;k++)assert(out[k]==field.at(j,k));
        }
        std::array<double,9> times;
        unsigned check=0;
        for(auto& time:times){
            auto start=std::chrono::steady_clock::now();
            check+=stream(field,out,rounds);
            auto dt=std::chrono::steady_clock::now()-start;
            time=std::chrono::duration<double,std::nano>(dt).count()/(rounds*rows);
        }
        std::sort(times.begin(),times.end());
        printf("%s %.2f ns per section, check %u\n",bonds?"bonds":"state",times[4],check);
    }
}
