#pragma once
#import <Foundation/Foundation.h>
#import <Metal/Metal.h>
#include "Tessellation.hpp"

namespace sw {
// Start the independent column diagrams while the CPU builds the landscape
// apron. The only synchronization is before reading back the cap topology
// during world creation. Gameplay and save restoration use ordinary Bed data.
class MetalBed final : public TerrainCaps {
    id<MTLCommandBuffer> command=nil;
    id<MTLBuffer> input=nil;
    id<MTLBuffer> result=nil;
    bool completed=false;
public:
    bool succeeded()const{return completed;}
    MetalBed(id<MTLCommandQueue> queue,BedStyle style){
        auto device=queue.device;
        if(style<BedStyle::Voronoi||!device.hasUnifiedMemory)return;
        NSString* path=[NSBundle.mainBundle pathForResource:@"Shaders" ofType:nil] ?: @"Shaders";
        NSError* error=nil;
        NSString* code=[NSString stringWithContentsOfFile:[path stringByAppendingPathComponent:@"Bed.metal"]
                                               encoding:NSUTF8StringEncoding error:&error];
        if(!code)return;
        auto options=[MTLCompileOptions new];
#if __MAC_OS_X_VERSION_MAX_ALLOWED >= 150000
        if(@available(macOS 15.0,*)){
            options.mathMode=MTLMathModeSafe;
        }else
#endif
        {
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Wdeprecated-declarations"
            options.fastMathEnabled=NO;
#pragma clang diagnostic pop
        }
        auto library=[device newLibraryWithSource:code options:options error:&error];
        auto kernel=[library newFunctionWithName:@"bedCaps"];
        if(!kernel)return;
        auto pipeline=[device newComputePipelineStateWithFunction:kernel error:&error];
        if(!pipeline)return;

        Layout layout;
        layout.style=style;
        input=[device newBufferWithLength:Layout::count*sizeof(V2) options:MTLResourceStorageModeShared];
        result=[device newBufferWithLength:Layout::count*sizeof(TerrainCap) options:MTLResourceStorageModeShared];
        if(!input||!result)return;
        auto* sites=static_cast<V2*>(input.contents);
        for(int k=0;k<Layout::count;k++)sites[k]=layout.centre(k%Layout::cols,k/Layout::cols);
        auto cmd=[queue commandBuffer];
        auto encoder=[cmd computeCommandEncoder];
        if(!encoder)return;
        encoder.label=@"Voronoi soil contacts";
        [encoder setComputePipelineState:pipeline];
        [encoder setBuffer:input offset:0 atIndex:0];
        [encoder setBuffer:result offset:0 atIndex:1];
        V4 bounds{Layout::x0,Layout::z0,Layout::x1,Layout::z1};
        simd_int2 shape{Layout::cols,Layout::rows};
        float span=2*Layout::pitch;
        [encoder setBytes:&bounds length:sizeof(bounds) atIndex:2];
        [encoder setBytes:&shape length:sizeof(shape) atIndex:3];
        [encoder setBytes:&span length:sizeof(span) atIndex:4];
        NSUInteger group=std::min<NSUInteger>(128,pipeline.maxTotalThreadsPerThreadgroup);
        [encoder dispatchThreads:MTLSizeMake(Layout::count,1,1) threadsPerThreadgroup:MTLSizeMake(group,1,1)];
        [encoder endEncoding];
        [cmd commit];
        command=cmd;
    }
    const V2* centres()const override{
        return command?static_cast<const V2*>(input.contents):nullptr;
    }
    const TerrainCap* finish()override{
        if(!command)return nullptr;
        [command waitUntilCompleted];
        if(command.status!=MTLCommandBufferStatusCompleted)return nullptr;
        completed=true;
        return static_cast<const TerrainCap*>(result.contents);
    }
    void discard()override{
        // The large staging buffers need not survive the rest of world
        // generation, particularly the creation of the patch meshes.
        command=nil;input=nil;result=nil;
    }
};
}
