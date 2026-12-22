#import "MetalBed.hpp"
#include "Bed.hpp"
#include <chrono>
#include <cstdio>

using namespace sw;
using Clock=std::chrono::steady_clock;

int main(){
    @autoreleasepool {
        auto device=MTLCreateSystemDefaultDevice();
        if(!device){fprintf(stderr,"Metal device unavailable\n");return 1;}
        auto queue=[device newCommandQueue];
        Layout layout;
        layout.style=BedStyle::Joined;
        MetalBed skipped(queue,BedStyle::Steps),fallback(nil,layout.style);
        assert(!skipped.finish()&&!fallback.finish());
        {
            MetalBed gpu(queue,layout.style);
            auto caps=gpu.finish();
            if(!caps){fprintf(stderr,"GPU topology unavailable\n");return 1;}
            int overflow=0;
            for(int id=0;id<layout.count;id++){
                auto& actual=caps[id];
                if(!actual.count){++overflow;continue;}
                auto expected=layout.make(id%layout.cols,id/layout.cols);
                assert(int(actual.count)==expected.count);
                for(uint32_t k=0;k<actual.count;k++){
                    auto& point=expected.points[k];
                    assert(actual.other[k]==point.other&&simd_all(actual.p[k]==point.p));
                }
            }
            assert(overflow<layout.count/100);
            printf("%s, %d soil caps matched, %d CPU fallbacks\n",device.name.UTF8String,layout.count-overflow,overflow);
        }
        // Include command encoding, source compilation, memory allocation,
        // cap evaluation, junction construction and all patch meshes.
        for(int run=0;run<3;run++)for(bool metal:{false,true})@autoreleasepool {
            auto start=Clock::now();
            Bed bed;
            if(metal){
                MetalBed gpu(queue,layout.style);
                bed.create(Landscape{},layout.style,&gpu);
                assert(gpu.succeeded()&&!gpu.centres()&&!gpu.finish());
            }else bed.create(Landscape{},layout.style);
            auto ms=std::chrono::duration<double,std::milli>(Clock::now()-start).count();
            printf("%s bed %.2f ms, %zu corners, %zu junctions\n",metal?"Metal":"CPU",ms,bed.rims.size(),bed.joints.size());
        }
    }
}
