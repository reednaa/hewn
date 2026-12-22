// Compile this file against either the reference or current engine headers.
// SW_METAL_BED also exercises the application's asynchronous soil generator.
#include "Exhibit.hpp"
#include "Archive.hpp"
#include <CommonCrypto/CommonDigest.h>
#include <cstdio>
#include <memory>
#if SW_METAL_BED
#include "MetalBed.hpp"
#endif

using namespace sw;

template<class T>static void digest(const std::vector<T>& data){
    size_t bytes=data.size()*sizeof(T);
    assert(bytes<=UINT32_MAX);
    unsigned char hash[CC_SHA256_DIGEST_LENGTH];
    CC_SHA256(data.data(),CC_LONG(bytes),hash);
    printf(",%zu,",bytes);
    for(auto octet:hash)printf("%02x",octet);
}

int main(){
    auto w=std::make_unique<World>();
    w->style=BedStyle::Joined;
#if SW_METAL_BED
    @autoreleasepool {
        MetalBed gpu([MTLCreateSystemDefaultDevice() newCommandQueue],w->style);
        w->build(&gpu);
        if(!gpu.succeeded()){fprintf(stderr,"Metal bed kernel unavailable\n");return 1;}
    }
#else
    w->build();
#endif
    puts("frame,save_bytes,save_sha256,moving_bytes,moving_sha256,landed_bytes,landed_sha256");
    Exhibit exhibit;
    for(int i=0;i<430;i++){
        exhibit.animate(*w,"cutaway",i/429.f,1.f/60);
        if(i==0||i==180||i==320||i==335||i==360||i==429){
            printf("%d",i);
            digest(archive::capture(*w,{},0));
            digest(w->moving.v);
            digest(w->forest.debris.landed.v);
            puts("");
        }
    }
}
