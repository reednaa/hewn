#include "Renderer.hpp"
#include <cassert>
#include <cstdio>
#include <memory>

using namespace sw;

// All spatial bins receive interleaved fixed, anchored and excluded
// triangles. Check stable source order even between parallel workers.
static void batches(){
    Mesh source;
#if __has_include("ValleyDraw.hpp")
    constexpr int side=64,x0=32,z0=32;
#else
    constexpr int side=18,x0=9,z0=11;
#endif
    std::array<std::vector<uint32_t>,side*side> expected[2];
    for(uint32_t i=0;i<35003;i++){
        int key=(i*137)%(side*side);
        int kind=(i/7)%3;
        V3 p{4.f*(key%side-x0)+1,0,4.f*(key/side-z0)+1};
        source.tri(p,p+X,p+Z,i,kind,Y);
        if(kind<2)expected[kind][key].push_back(i);
    }
    Batches ranges[2];
    std::vector<Vertex> output[2];
    Batches::group(source,ranges[0],&ranges[1],[](const Vertex& v){
        return v.attrs==2?-1:int(v.attrs);
    },[&](int kind,int count){
        output[kind].resize(count);
        return output[kind].data();
    });
    for(int kind=0;kind<2;kind++){
        size_t next=0,bin=0;
        for(const auto& ids:expected[kind])if(!ids.empty()){
            const auto& range=ranges[kind].groups.at(bin++);
            assert(range.start==int(next)&&range.count==int(ids.size()*3));
            assert(range.bounds.lo.y==(kind?-1.2f:0.f)&&range.bounds.hi.y==0);
            for(auto id:ids)for(int j=0;j<3;j++)assert(output[kind].at(next++).albedo==id);
        }
        assert(next==output[kind].size()&&bin==ranges[kind].groups.size());
    }
    puts("35,003 interleaved triangles retained stable order and correct anchored bounds.");
}

// Exercise a large parallel copy, an append over an outstanding reader,
// replacement while busy and in-place reuse after the queue has drained.
static void generations(id<MTLDevice> device,id<MTLCommandQueue> queue){
    constexpr size_t count=3*65537;
    Mesh source;
    source.v.reserve(count+3);
    for(size_t k=0;k<count;k++)source.v.emplace_back(V3{float(k),0,0},Y,0x302010,Loose);
    Geometry chips;
    id<MTLCommandBuffer> commands[3]{};
    id<MTLBuffer> snapshots[3]{};
    for(int i=0;i<3;i++){
        if(i==1)for(int k=0;k<3;k++)source.v.emplace_back(V3{float(count+k),0,0},Y,0x302010,Loose);
        if(i==2)for(auto& v:source.v)v.y=1;
        auto cmd=commands[i]=[queue commandBuffer];
        auto previous=chips.vertices;
        chips.append(device,source,i==2,cmd);
        if(i==1)assert(previous==chips.vertices);
        if(i==2)assert(previous!=chips.vertices);
        auto bytes=source.v.size()*sizeof(Vertex);
        snapshots[i]=FrameUpload::buffer(device,bytes);
        auto copy=[cmd blitCommandEncoder];
        [copy copyFromBuffer:chips.vertices sourceOffset:0 toBuffer:snapshots[i] destinationOffset:0 size:bytes];
        [copy endEncoding];
    }
    for(auto cmd:commands)[cmd commit];
    for(int i=0;i<3;i++){
        [commands[i] waitUntilCompleted];
        assert(!commands[i].error);
        auto* vertices=static_cast<const Vertex*>(snapshots[i].contents);
        for(size_t k=0;k<snapshots[i].length/sizeof(Vertex);k++)
            assert(vertices[k].x==float(k)&&vertices[k].y==float(i==2));
    }
    auto previous=chips.vertices;
    for(auto& v:source.v)v.y=2;
    auto cmd=[queue commandBuffer];
    chips.append(device,source,2,cmd);
    assert(chips.vertices==previous);
    assert(!std::memcmp(chips.vertices.contents,source.v.data(),source.v.size()*sizeof(Vertex)));
    [cmd commit];
    [cmd waitUntilCompleted];
    assert(!cmd.error);
    puts("Debris generations retained exact vertex ranges and reused only idle storage.");
}

// Keep several commands uncommitted until all their input buffers have
// been acquired. A fixed modulo ring would corrupt frame 0 on frame 3.
int main(){
    @autoreleasepool {
        auto device=MTLCreateSystemDefaultDevice();
        assert(device);
        auto queue=[device newCommandQueue];
        batches();
        generations(device,queue);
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
