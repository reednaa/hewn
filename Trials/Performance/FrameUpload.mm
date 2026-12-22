#include "FrameUpload.hpp"
#include <cassert>
#include <cstdio>
#include <memory>

using namespace sw;

// Keep several commands uncommitted until all their input buffers have
// been acquired. A fixed modulo ring would corrupt frame 0 on frame 3.
int main(){
    @autoreleasepool {
        auto device=MTLCreateSystemDefaultDevice();
        assert(device);
        auto queue=[device newCommandQueue];
        auto owner=std::make_unique<World>();
        auto& w=*owner;
        auto& b=w.bed;
        auto& m=w.meadow;
        b.supports.resize(Bed::count);
        w.anchorCells={0,Bed::count-1};
        w.anchorStone={false,false};
        constexpr int count=279;
        m.retained.assign(count,1.f);
        m.flex.slot.assign(count,-1);
        std::vector<int> slot(count);
        for(int i=0;i<count;i++)slot[i]=count-1-i;

        struct Sample {
            V2 support,anchor;
            GrassPose bent,cut;
            Vertex v;
        };
        FrameUploads uploads;
        constexpr int batch=5;
        id<MTLCommandBuffer> commands[batch]{};
        id<MTLBuffer> results[batch]{};
        for(int pass=0;pass<3;pass++){
            for(int i=0;i<batch;i++){
                int tick=pass*batch+i+1;
                for(int k:{0,Bed::count-1,20+Bed::cols*20,40*Bed::cols-1}){
                    b.supports[k]=V2{-tick*.001f,tick*.002f};
                    ++b.patches[Bed::block(k%Bed::cols,k/Bed::cols)].revision;
                }
                ++b.revision;
                if(tick==6||tick==9){
                    ++w.structureRevision;
                    if(tick==6)w.supportMask=b.supports;
                    else w.supportMask.clear();
                }
                if(!w.supportMask.empty()){
                    w.supportMask=b.supports;
                    w.supportMask[245].y=2.f;
                }

                if(tick&1){
                    auto& pose=m.flex.touch(1).pose;
                    for(auto& axis:pose.joints)axis=uint32_t(tick);
                }else m.flex.erase(1);
                if(tick&1){
                    m.retained.back()=1.f-tick*.01f;
                    ++m.cuts;
                }
                if(tick==8){
                    w.anchorCells.push_back(245);
                    w.anchorStone.push_back(false);
                }
                ++m.revision;
                w.moving.v.clear();
                w.moving.tri(Y*tick,X,Z,0x102030,Timber);

                auto cmd=commands[i]=[queue commandBuffer];
                auto& frame=uploads.acquire(cmd);
                frame.ground(device,w);
                frame.meadow(device,m,slot);
                frame.geometry(device,w.moving);
                auto& supports=w.supportMask.empty()?b.supports:w.supportMask;
                assert(frame.anchors.length>=w.anchorCells.size()*sizeof(V2));
                for(size_t i=0;i<w.anchorCells.size();i++)
                    assert(simd_equal(static_cast<V2*>(frame.anchors.contents)[i],w.anchorSupport(i+1)));
                assert(!std::memcmp(frame.supports.contents,supports.data(),supports.size()*sizeof(V2)));
                for(int k=0;k<count;k++){
                    auto expected=m.pose(k);
                    auto p=static_cast<GrassPose*>(frame.poses.contents);
                    assert(!std::memcmp(&expected,p+slot[k],sizeof(expected)));
                }
                results[i]=FrameUpload::buffer(device,sizeof(Sample));
                auto e=[cmd blitCommandEncoder];
                auto copy=[&](id<MTLBuffer> src,size_t offset,size_t dest,size_t bytes){
                    [e copyFromBuffer:src sourceOffset:offset toBuffer:results[i] destinationOffset:dest size:bytes];
                };
                copy(frame.supports,(Bed::count-1)*sizeof(V2),offsetof(Sample,support),sizeof(V2));
                copy(frame.anchors,sizeof(V2),offsetof(Sample,anchor),sizeof(V2));
                copy(frame.poses,slot[1]*sizeof(GrassPose),offsetof(Sample,bent),sizeof(GrassPose));
                copy(frame.poses,slot.back()*sizeof(GrassPose),offsetof(Sample,cut),sizeof(GrassPose));
                copy(frame.moving,0,offsetof(Sample,v),sizeof(Vertex));
                [e endEncoding];
            }
            for(auto cmd:commands)[cmd commit];
            for(int i=0;i<batch;i++){
                [commands[i] waitUntilCompleted];
                assert(!commands[i].error);
                int tick=pass*batch+i+1;
                const auto& sample=*static_cast<const Sample*>(results[i].contents);
                assert(sample.support.x==-tick*.001f&&sample.anchor.y==tick*.002f);
                assert(sample.cut.retained==1.f-((tick-1)|1)*.01f&&sample.v.y==tick);
                assert(sample.bent.joints[0]==((tick&1)?uint32_t(tick):0u));
            }
        }
        puts("15 queued frames retained exact terrain, anchor, grass and moving geometry data.");
    }
}
