#pragma once
#import <Metal/Metal.h>
#include "World.hpp"
#include <cstring>

namespace sw {

// A frame owns its shared buffers until Metal has finished reading them.
// Each slot also remembers exactly which CPU state is already resident.
// Serial captures use one slot. Interactive play can overlap three frames.
struct FrameUpload {
    id<MTLCommandBuffer> submitted=nil;
    id<MTLBuffer> people=nil;
    id<MTLBuffer> moving=nil,poses=nil,supports=nil,anchors=nil;
    int grassRevision=-1,cuts=-1,bedRevision=-1,structureRevision=-1;
    std::array<int,Bed::across*Bed::down> patches{};
    std::vector<float> fractions;
    std::vector<int> bent;

    static id<MTLBuffer> buffer(id<MTLDevice> device,size_t bytes){
        auto b=[device newBufferWithLength:bytes options:MTLResourceStorageModeShared];
        if(!b)throw std::runtime_error("Frame upload allocation failed");
        return b;
    }
    void geometry(id<MTLDevice> device,const Mesh& mesh){
        size_t bytes=mesh.v.size()*sizeof(Vertex);
        if(!bytes)return;
        if(!moving||moving.length<bytes||(moving.length>4*1024*1024&&moving.length>4*bytes))
            moving=buffer(device,bytes+bytes/4);
        std::memcpy(moving.contents,mesh.v.data(),bytes);
    }

    // Slot indices follow the original material IDs. The GPU buffer stays
    // in spatial draw order. Revisit previous bends as well as current ones
    // so a recovering stem cannot retain a stale joint after leaving flex.
    void meadow(id<MTLDevice> device,const Meadow& m,const std::vector<int>& slot){
        if(slot.empty()||grassRevision==m.revision)return;
        bool first=!poses;
        if(first)poses=buffer(device,slot.size()*sizeof(GrassPose));
        auto* dst=static_cast<GrassPose*>(poses.contents);
        if(first){
            fractions=m.retained;
            for(size_t i=0;i<slot.size();i++)dst[slot[i]]={fractions[i]};
        }
        // Only sever() changes a growing blade's retained fraction and it
        // increments cuts. Footfalls and recovery can skip this scan entirely.
        if(!first&&cuts!=m.cuts){
            for(size_t i=0;i<slot.size();i+=64){
                size_t end=std::min(i+64,slot.size());
                if(!std::memcmp(fractions.data()+i,m.retained.data()+i,(end-i)*sizeof(float)))continue;
                for(size_t j=i;j<end;j++)if(fractions[j]!=m.retained[j]){
                    fractions[j]=m.retained[j];
                    dst[slot[j]].retained=fractions[j];
                }
            }
        }
        cuts=m.cuts;
        for(int id:bent)if(m.flex.slot[id]<0)dst[slot[id]]={m.retained[id]};
        bent.clear();
        for(const auto& record:m.flex.records){
            auto pose=record.pose;
            pose.retained=m.retained[record.id];
            dst[slot[record.id]]=pose;
            bent.push_back(record.id);
        }
        grassRevision=m.revision;
    }

    void ground(id<MTLDevice> device,const World& w){
        if(bedRevision==w.bed.revision&&structureRevision==w.structureRevision)return;
        const auto& source=w.supportMask.empty()?w.bed.supports:w.supportMask;
        bool all=!supports||structureRevision!=w.structureRevision;
        if(!supports||supports.length<source.size()*sizeof(V2)){
            supports=buffer(device,std::max<size_t>(16,source.size()*sizeof(V2)+4096));all=true;
        }
        all|=bool(w.bed.terrain);
        auto* dst=static_cast<V2*>(supports.contents);
        if(all)std::memcpy(dst,source.data(),source.size()*sizeof(V2));
        for(int k=0;!w.bed.terrain&&k<int(patches.size());k++){
            int stamp=w.bed.patches[k].revision;
            if(!all&&stamp==patches[k])continue;
            patches[k]=stamp;
            if(all)continue;
            // The physical bed and the support buffer share row-major IDs.
            int start=(k%Bed::across+k/Bed::across*Bed::cols)*Bed::tile;
            for(int row=0;row<Bed::tile;row++,start+=Bed::cols)
                std::memcpy(dst+start,source.data()+start,Bed::tile*sizeof(V2));
        }
        if(!w.anchorCells.empty()){
            size_t size=w.anchorCells.size()*sizeof(V2);
            if(!anchors||anchors.length<size)anchors=buffer(device,size);
            auto* out=static_cast<V2*>(anchors.contents);
            for(uint32_t k=1;k<=w.anchorCells.size();k++)*out++=w.anchorSupport(k);
        }else anchors=nil;
        structureRevision=w.structureRevision;
        bedRevision=w.bed.revision;
    }
};

struct FrameUploads {
    std::array<FrameUpload,3> slots;
    FrameUpload& acquire(id<MTLCommandBuffer> cmd){
        for(auto& slot:slots){
            if(slot.submitted&&slot.submitted.status<MTLCommandBufferStatusCompleted)continue;
            slot.submitted=cmd;
            return slot;
        }
        // The queue may be deeper than the cache. Commands retain the old
        // resources, so replacing one slot never waits or overwrites data.
        slots.front()={};
        slots.front().submitted=cmd;
        return slots.front();
    }
};
}
