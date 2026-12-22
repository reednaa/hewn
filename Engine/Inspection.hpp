#pragma once
#import <Metal/Metal.h>
#include "Interface.hpp"

namespace sw {

// An orthographic view of the selected objects. The models are read
// directly from the inventory. Cache only their rendered thumbnails, with
// invalidation on a change of selection, layout or camera rotation.
struct Inspection {
    struct View {
        uint64_t id;
        float x,y,w,h,roll,turn;
        int edgeLoss;float zoom;
        bool operator==(const View&)const=default;
    };
    struct Projected {float x,y,z; C tint;};
    static_assert(sizeof(Projected)==16);
    std::vector<View> wanted,shown;
    std::vector<const Artifact*> models;
    std::vector<Projected> projected;
    id<MTLRenderPipelineState> pipeline=nil;
    id<MTLDepthStencilState> test=nil;
    id<MTLTexture> samples=nil,depth=nil,sheet=nil;
    void init(id<MTLDevice> device,id<MTLLibrary> library){
        auto pipe=[MTLRenderPipelineDescriptor new];
        pipe.vertexFunction=[library newFunctionWithName:@"inspectVertex"];
        pipe.fragmentFunction=[library newFunctionWithName:@"inspectFragment"];
        pipe.colorAttachments[0].pixelFormat=MTLPixelFormatBGRA8Unorm;
        pipe.depthAttachmentPixelFormat=MTLPixelFormatDepth32Float;
        pipe.rasterSampleCount=4;
        NSError* error=nil;
        pipeline=[device newRenderPipelineStateWithDescriptor:pipe error:&error];
        if(!pipeline)throw std::runtime_error(error.localizedDescription.UTF8String);
        auto d=[MTLDepthStencilDescriptor new];
        d.depthCompareFunction=MTLCompareFunctionLess;
        d.depthWriteEnabled=YES;
        test=[device newDepthStencilStateWithDescriptor:d];
    }
    void start(){wanted.clear();models.clear();}
    void add(Rect r,const ArtifactRef& a,float roll,float turn,float zoom=1){
        wanted.push_back({a->id,r.x,r.y,r.w,r.h,roll,turn,a->edgeLoss(),zoom});
        models.push_back(a.get());
    }
    void project(const View& v,const Mesh& shape){
        float c=cosf(v.turn),s=sinf(v.turn),l=cosf(v.roll),h=sinf(v.roll);
        constexpr float pitch=.157f;
        auto transform=[&](V3 p){
            float x=c*p.x+s*p.z,z=c*p.z-s*p.x;
            float y=cosf(pitch)*p.y-sinf(pitch)*z;
            return V3{x*l+y*h,y*l-x*h,cosf(pitch)*z+sinf(pitch)*p.y};
        };
        shaping::Extents bounds;
        for(auto& vertex:shape.v)bounds.add(transform(shaping::xyz(vertex)));
        auto size=simd_max(bounds.size(),V3{.00001f,.00001f,.00001f});
        float scale=std::min((v.w-3)/size.x,(v.h-3)/size.y)*v.zoom;
        V3 center=bounds.mid();
        V3 sun=unit(V3{-.72f,.84f,.59f});
        for(const auto& vertex:shape.v){
            V3 p=transform(shaping::xyz(vertex))-center;
            V3 n=transform(shaping::normal(vertex));
            if(n.z<0)n=-n;
            float k=saturate(simd_dot(n,sun));
            float rim=sq(sq(1.f-fabsf(n.z)));
            V3 light=V3{.72f,.79f,.89f}+V3{.76f,.69f,.59f}*k;
            V3 albedo=rgb(vertex.albedo);
            C tint=hex(light*albedo+V3{19,24,29}*rim+V3{6,6,9});
            float u=(v.x+v.w*.5f+p.x*scale)/Interface::width;
            float t=(v.y+v.h*.5f-p.y*scale)/Interface::height;
            projected.push_back({2*u-1,1-2*t,.5f-.95f*p.z/size.z,tint});
        }
    }
    id<MTLTexture> render(id<MTLDevice> device,id<MTLCommandBuffer> cmd,id<MTLTexture> fallback){
        if(wanted.empty())return fallback;
        if(shown==wanted&&sheet)return sheet;
        if(!sheet){
            auto make=[&](MTLPixelFormat fmt,bool multi)->id<MTLTexture>{
                auto d=[MTLTextureDescriptor texture2DDescriptorWithPixelFormat:fmt
                        width:int(Interface::width*2) height:int(Interface::height*2) mipmapped:NO];
                if(multi){
                    d.textureType=MTLTextureType2DMultisample;
                    d.sampleCount=4;
                    d.storageMode=MTLStorageModeMemoryless;
                    d.usage=MTLTextureUsageRenderTarget;
                }else{
                    d.storageMode=MTLStorageModePrivate;
                    d.usage=MTLTextureUsageRenderTarget|MTLTextureUsageShaderRead;
                }
                auto texture=[device newTextureWithDescriptor:d];
                if(!texture)throw std::runtime_error("Could not allocate object preview");
                return texture;
            };
            samples=make(MTLPixelFormatBGRA8Unorm,true);
            depth=make(MTLPixelFormatDepth32Float,true);
            sheet=make(MTLPixelFormatBGRA8Unorm,false);
        }
        projected.clear();
        for(size_t i=0;i<wanted.size();i++)project(wanted[i],models[i]->shape);
        auto data=[device newBufferWithBytes:projected.data() length:projected.size()*sizeof(Projected)
                    options:MTLResourceStorageModeShared];
        if(!data)throw std::runtime_error("Could not upload object preview");
        auto rp=[MTLRenderPassDescriptor renderPassDescriptor];
        auto color=rp.colorAttachments[0];
        color.texture=samples;
        color.resolveTexture=sheet;
        color.loadAction=MTLLoadActionClear;
        color.clearColor=MTLClearColorMake(0,0,0,0);
        color.storeAction=MTLStoreActionMultisampleResolve;
        rp.depthAttachment.texture=depth;
        rp.depthAttachment.clearDepth=1.f;
        rp.depthAttachment.loadAction=MTLLoadActionClear;
        rp.depthAttachment.storeAction=MTLStoreActionDontCare;
        auto pass=[cmd renderCommandEncoderWithDescriptor:rp];
        pass.label=@"Selected materials";
        [pass setRenderPipelineState:pipeline];
        [pass setDepthStencilState:test];
        [pass setVertexBuffer:data offset:0 atIndex:0];
        [pass drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:projected.size()];
        [pass endEncoding];
        shown=wanted;
        return sheet;
    }
};
}
