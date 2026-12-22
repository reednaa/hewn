#pragma once
#import <Metal/Metal.h>
#include "HumanVoxels.hpp"
#include "FrameUpload.hpp"
#include "Visibility.hpp"

namespace sw {

// Rigid motion only changes a 128-byte record. Parts with the same
// appearance share one immutable volume and one instanced draw call.
struct HumanDraw {
    using Model=anatomy::HumanVoxels;
    using Person=anatomy::Human;
    using Pump=anatomy::Circulation;
    struct Instance {V4 origin,x,y,z,extent,phase,fill,chambers;};
    static_assert(sizeof(Instance)==128);
    struct Batch {
        id<MTLBuffer> volume=nil,shadow=nil;
        int vertices=0,occupied=0;
        unsigned last=0;
        V3 lower{},size{};
        std::vector<Instance> instances;
        size_t offset=0;
    };
    std::map<std::vector<uint32_t>,Batch> batches;
    unsigned frame=0;
    id<MTLBuffer> poses=nil;
    int count=0,calls=0;
    size_t bytes=0;
    id<MTLRenderPipelineState> surface=nil,msSurface=nil,depth=nil;

    void add(id<MTLDevice> device,const Person& body,int part,bool grasp,Model::Layer layer){
        using namespace anatomy;
        auto& f=body.pose[part];
        if(part!=LHand&&part!=RHand)grasp=false;
        std::vector<uint32_t> key={uint32_t(part),uint32_t(layer),uint32_t(grasp)};
        if(layer==Model::Clothes){
            if(part==Head)for(int i:{0,1})key.push_back(body.sight(i)>.15f&&body.alert()>0);
            for(auto& h:body.fluid.holes)if(h.part==part){
                for(float x:{h.p.x,h.p.y,h.p.z,h.n.x,h.n.y,h.n.z,h.area})key.push_back(std::bit_cast<uint32_t>(x));
            }
        }
        if(layer==Model::Anatomy)for(auto amount:body.lost[part])key.push_back(std::bit_cast<uint32_t>(float(amount)));
        auto& batch=batches[key];
        if(!batch.volume){
            Model model;
            Mesh source;
            model.bake(body,part,layer,grasp,source);
            batch.volume=[device newBufferWithBytes:model.data.data() length:model.data.size()*4 options:MTLResourceStorageModeShared];
            if(!batch.volume)throw std::runtime_error("Player voxel buffer allocation failed");
            batch.occupied=model.occupied;
            batch.lower=model.lower;batch.size=model.size;
            if(!source.v.empty()){
                batch.vertices=int(source.v.size());
                batch.shadow=FrameUpload::buffer(device,source.v.size()*3*sizeof(float));
                float* out=static_cast<float*>(batch.shadow.contents);
                for(auto& v:source.v){
                    V3 p=shaping::xyz(v)-model.lower;
                    *out++=p.x;*out++=p.y;*out++=p.z;
                }
            }
        }
        batch.last=frame;
        auto vec=[](V3 p,float a=0.f){return V4{p.x,p.y,p.z,a};};
        auto& c=body.circuit.channels;
        auto& a=c[Pump::node(part,Pump::Arterial)];
        auto& b=c[Pump::node(part,Pump::Capillary)];
        auto& v=c[Pump::node(part,Pump::Venous)];
        batch.instances.push_back({vec(f.point(batch.lower)),vec(f.x),vec(f.y),vec(f.z),vec(batch.size,Model::pitch),
            {a.displacement/8,v.displacement/16,b.displacement/8,c[Pump::Right].displacement/32},
            {a.fill(),v.fill(),b.fill(),0},
            {c[Pump::Left].fill(),c[Pump::Right].fill(),.5f*(c[Pump::LungL].fill()+c[Pump::LungR].fill()),0}});
        ++count;
    }
    void prepare(id<MTLDevice> device,const World& world,FrameUpload& upload,const Frustum* view){
        using namespace anatomy;
        ++frame;count=calls=0;bytes=0;
        for(auto& [key,b]:batches)b.instances.clear();
        auto submit=[&](const Person& person,bool player){
            if(!person.active)return;
            Model::Layer layer=person.inspect&&person.inside?
                (person.vascular?Model::BloodView:Model::Anatomy):Model::Clothes;
            bool animated=player&&world.actions.striking();
            bool bow=player&&world.actions.drawingTool()&&(!person.inspect||person.reach>.5f);
            for(int i=0;i<Parts;i++){
                if(player&&!person.inspect&&(i==Head||i==Neck||(animated&&i>=LArm&&i<=RHand)))continue;
                auto& f=person.pose[i];
                V3 half=sections()[i].bounds+.055f;
                V3 radius=simd_abs(f.x)*half.x+simd_abs(f.y)*half.y+simd_abs(f.z)*half.z;
                if(view&&!view->sees({f.origin-radius,f.origin+radius}))continue;
                add(device,person,i,bow,layer);
            }
        };
        submit(world.body,true);
        for(auto& person:world.figures)submit(person,false);
        std::erase_if(batches,[&](auto& entry){return frame-entry.second.last>30;});
        if(!count)return;
        size_t size=count*sizeof(Instance);
        if(!upload.people||upload.people.length<size)upload.people=FrameUpload::buffer(device,size);
        poses=upload.people;
        size_t offset=0;
        for(auto& [key,b]:batches)if(!b.instances.empty()){
            ++calls;bytes+=b.volume.length+b.shadow.length;
            b.offset=offset;
            size_t n=b.instances.size()*sizeof(Instance);
            std::memcpy(static_cast<uint8_t*>(poses.contents)+offset,b.instances.data(),n);
            offset+=n;
        }
    }
    void draw(id<MTLRenderCommandEncoder> e,bool ms,bool shadow=false)const{
        if(!count)return;
        [e setRenderPipelineState:shadow?depth:ms?msSurface:surface];
        for(auto& [key,b]:batches){
            if(b.instances.empty()||(shadow&&!b.vertices))continue;
            [e setVertexBuffer:poses offset:b.offset atIndex:3];
            if(shadow)[e setVertexBuffer:b.shadow offset:0 atIndex:0];
            else{
                [e setFragmentBuffer:poses offset:b.offset atIndex:3];
                [e setFragmentBuffer:b.volume offset:0 atIndex:0];
            }
            [e drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:shadow?b.vertices:18 instanceCount:b.instances.size()];
        }
    }
};
}
