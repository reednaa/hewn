#pragma once
#import <Metal/Metal.h>
#include "Visibility.hpp"

namespace sw {

// The opaque, reflection and local shadow passes use independent index
// ranges. Bound each stream once, then compact for all views. Metal
// tracks the private buffers across command encoders and queued frames.
// Each range is small enough for 16-bit indices relative to its base vertex.
struct DebrisCulling {
    static constexpr uint32_t block=96,threads=512,span=block*threads;
    static_assert(span<65536);
    struct View {
        V3 eye;
        V4 x,y,z;
        float offset;
        View(const Frustum& f):eye(f.eye),x(f.x),y(f.y),z(f.z),offset(f.offset){}
    };
    using Draw=MTLDrawIndexedPrimitivesIndirectArguments;
    static_assert(sizeof(Draw)==20&&sizeof(View)==80);
    id<MTLComputePipelineState> bound=nil,compact=nil;
    id<MTLBuffer> boxes=nil,indices=nil,draws=nil;
    uint32_t capacity=0,groups=0,processed=0,views=0;
    int revision=-1;

    void init(id<MTLDevice> device,id<MTLLibrary> shaders){
        bound=[device newComputePipelineStateWithFunction:[shaders newFunctionWithName:@"boundChips"] error:nil];
        compact=[device newComputePipelineStateWithFunction:[shaders newFunctionWithName:@"compactChips"] error:nil];
        if(bound.threadExecutionWidth!=32||compact.threadExecutionWidth!=32||
           bound.maxTotalThreadsPerThreadgroup<256||compact.maxTotalThreadsPerThreadgroup<threads)compact=nil;
    }
    void reset(){
        boxes=indices=draws=nil;
        capacity=groups=processed=views=0;
    }
    void prepare(id<MTLCommandBuffer> cmd,id<MTLBuffer> vertices,uint32_t count,int stamp,
                 const Frustum& camera,const Frustum& mirror,const Frustum* light=nullptr){
        groups=0;
        if(!compact||count<4*span)return;
        uint32_t nViews=light?3:2;
        // Only the moving stream casts a local shadow. Its contents can
        // change at constant vertex count, so rebuild every bound.
        if(light)processed=0;
        groups=(count+span-1)/span;
        if(groups>capacity||views!=nViews){
            capacity=groups+groups/4;
            views=nViews;
            size_t entries=size_t(capacity)*span*views;
            if(entries>UINT32_MAX||entries*sizeof(uint16_t)>cmd.device.maxBufferLength){
                reset();return;
            }
            auto allocate=[&](size_t size){
                return [cmd.device newBufferWithLength:size options:MTLResourceStorageModePrivate];
            };
            boxes=allocate(size_t(capacity)*threads*2*sizeof(V3));
            indices=allocate(entries*sizeof(uint16_t));
            draws=allocate(size_t(capacity)*views*sizeof(Draw));
            if(!boxes||!indices||!draws){reset();return;}
            processed=0;
        }
        if(stamp!=revision||processed>count)processed=0;
        if(processed<count){
            auto encoder=[cmd computeCommandEncoder];
            encoder.label=@"Bound geometry";
            [encoder setComputePipelineState:bound];
            [encoder setBuffer:vertices offset:0 atIndex:0];
            [encoder setBuffer:boxes offset:0 atIndex:1];
            simd_uint2 range={processed/block,count};
            [encoder setBytes:&range length:sizeof(range) atIndex:2];
            uint32_t n=(count+block-1)/block-range.x;
            [encoder dispatchThreadgroups:MTLSizeMake((n+7)/8,1,1) threadsPerThreadgroup:MTLSizeMake(256,1,1)];
            [encoder endEncoding];
            processed=count;
            revision=stamp;
        }
        auto encoder=[cmd computeCommandEncoder];
        encoder.label=@"Cull geometry";
        [encoder setComputePipelineState:compact];
        [encoder setBuffer:boxes offset:0 atIndex:0];
        [encoder setBuffer:indices offset:0 atIndex:1];
        [encoder setBuffer:draws offset:0 atIndex:2];
        View frusta[]={camera,mirror,light?*light:camera};
        [encoder setBytes:frusta length:views*sizeof(View) atIndex:3];
        [encoder setBytes:&count length:sizeof(count) atIndex:4];
        [encoder dispatchThreadgroups:MTLSizeMake(groups,views,1) threadsPerThreadgroup:MTLSizeMake(threads,1,1)];
        [encoder endEncoding];
    }
    void draw(id<MTLRenderCommandEncoder> e,id<MTLBuffer> vertices,uint32_t view)const{
        [e setVertexBuffer:vertices offset:0 atIndex:0];
        for(uint32_t i=0;i<groups;i++)
            [e drawIndexedPrimitives:MTLPrimitiveTypeTriangle indexType:MTLIndexTypeUInt16
                    indexBuffer:indices indexBufferOffset:0 indirectBuffer:draws
                    indirectBufferOffset:(i+groups*view)*sizeof(Draw)];
    }
};
}
