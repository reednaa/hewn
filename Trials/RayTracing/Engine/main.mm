#include "Session.hpp"
int main(int argc,char** argv){
    @autoreleasepool {
        try {
            auto dev=MTLCreateSystemDefaultDevice();
            if(!dev)throw std::runtime_error("No Metal device. Run from a local Mac user session.");
            fprintf(stderr,"%s | supportsRaytracing %d | supportsRaytracingFromRender %d | Apple7 %d | Apple9 %d\n",
                    dev.name.UTF8String,dev.supportsRaytracing,dev.supportsRaytracingFromRender,
                    [dev supportsFamily:MTLGPUFamilyApple7],[dev supportsFamily:MTLGPUFamilyApple9]);
            if(argc==1)return 0;
            sw::Options options(argc,argv);
            if(options.window())throw std::runtime_error("Specify --png path.png or --bench N");
            sw::Session game(options);
            game.capture();
            return 0;
        }catch(const std::exception& e){fprintf(stderr,"%s\n",e.what());return 1;}
    }
}
