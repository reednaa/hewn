#include "DebrisCulling.hpp"
#include <cassert>
#include <cstdio>

using namespace sw;

// Compare actual GPU indirect arguments and every live index with a CPU
// walk. This catches ordering errors even when overlapping fragments happen
// to have the same color. Run from the repository root on Apple Silicon.
int main(){
    @autoreleasepool {
        auto device=MTLCreateSystemDefaultDevice();
        auto queue=[device newCommandQueue];
        assert(queue);
        auto source=[](NSString* name){
            NSString* text=[NSString stringWithContentsOfFile:name encoding:NSUTF8StringEncoding error:nil];
            assert(text);
            return text;
        };
        auto world=source(@"Shaders/World.metal");
        auto header=[world substringToIndex:[world rangeOfString:@"constant float nearZ"].location];
        auto code=[header stringByAppendingString:source(@"Shaders/Debris.metal")];
        NSError* error=nil;
        auto library=[device newLibraryWithSource:code options:nil error:&error];
        if(!library)NSLog(@"%@",error);
        assert(library);
        DebrisCulling fixed;
        fixed.init(device,library);
        assert(fixed.compact);
        auto moving=fixed;
        constexpr uint32_t span=DebrisCulling::span,block=DebrisCulling::block;
        RNG random{157};
        Mesh mesh;
        uint32_t previous=0;
        int stamp=1;
        for(uint32_t n:{4*span,4*span+3,4*span+block-3,5*span,9*span-3,4*span+6,4*span+6,5*span+15}){
            if(n<=previous){mesh.v.clear();++stamp;}
            previous=n;
            for(uint32_t i=mesh.v.size();i<n;){
                float x=random.range(-9,9),z=random.range(-9,9);
                V3 p={x,random.range(-1,4),z};
                for(uint32_t end=std::min(n,i+block);i<end;i+=3)
                    mesh.tri(p,p+X*.02f,p+Y*.02f,0x605433,Timber);
            }
            auto vertices=[device newBufferWithBytes:mesh.v.data() length:n*sizeof(Vertex) options:MTLResourceStorageModeShared];
            for(int step=0;step<6;step++){
                bool dynamic=step>=3;
                auto& pass=dynamic?moving:fixed;
                auto* data=static_cast<Vertex*>(vertices.contents);
                float y=step%3==0?1.f:step%3==1?32.f:-32.f;
                if(dynamic){
                    for(uint32_t j=0;j<n;j++)data[j].y=mesh.v[j].y+y;
                    data[0].attrs=Wheel;
                    data[block].attrs=1u<<16;
                }
                Frustum views[]={Frustum(Y*y,-Z,X,Y),Frustum(Y*y,Y,X,Z),Frustum::sunlight(Y*y,X,Z)};
                auto cmd=[queue commandBuffer];
                pass.prepare(cmd,vertices,n,stamp,views[0],views[1],dynamic?&views[2]:nullptr);
                assert(pass.groups==(n+span-1)/span);
                auto blit=[cmd blitCommandEncoder];
                auto read=[&](id<MTLBuffer> src){
                    auto dst=[device newBufferWithLength:src.length options:MTLResourceStorageModeShared];
                    [blit copyFromBuffer:src sourceOffset:0 toBuffer:dst destinationOffset:0 size:src.length];
                    return dst;
                };
                auto args=read(pass.draws),positions=read(pass.indices);
                [blit endEncoding];
                [cmd commit];[cmd waitUntilCompleted];
                if(cmd.error)NSLog(@"%@",cmd.error);
                assert(!cmd.error);
                assert(pass.views==(dynamic?3:2));
                for(uint32_t eye=0;eye<pass.views;eye++)for(uint32_t k=0;k<pass.groups;k++){
                    auto& draw=static_cast<const DebrisCulling::Draw*>(args.contents)[eye*pass.groups+k];
                    assert(draw.instanceCount==1&&draw.baseInstance==0);
                    assert(draw.baseVertex==int(k*span));
                    assert(draw.indexStart+draw.indexCount<=positions.length/sizeof(uint16_t));
                    auto stream=static_cast<const uint16_t*>(positions.contents)+draw.indexStart;
                    uint32_t seen=0;
                    for(uint32_t i=k*span;i<std::min(n,(k+1)*span);i+=block){
                        Bounds box;
                        uint32_t end=std::min(n,i+block);
                        for(uint32_t j=i;j<end;j++)box.include(data[j]);
                        if(!(dynamic&&i<2*block)&&!views[eye].sees(box))continue;
                        for(uint32_t j=i;j<end;j++){
                            assert(seen<draw.indexCount);
                            assert(draw.baseVertex+stream[seen++]==int(j));
                        }
                    }
                    assert(seen==draw.indexCount);
                }
            }
        }
        puts("120 camera and shadow passes matched every ordered CPU index, including partial, empty and rebuilt ranges.");
    }
}
