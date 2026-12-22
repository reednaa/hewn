#pragma once
#import <Metal/Metal.h>
#include "Display.hpp"
#include "Interface.hpp"

namespace sw {

// The hotbar and workbench draw the actual inventory meshes. Pack only
// their visible rectangles into a sheet of drawable-resolution pixels.
struct Inspection {
    struct Tile {
        NSUInteger x,y,w,h;
        bool operator==(const Tile&)const=default;
    };
    struct View {
        uint64_t id;
        Tile tile;
        float cx,cy,w,h,roll,turn;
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
    Viewport viewport;
    NSUInteger cursor=0,row=0,width=0,height=0;
    void resize(Viewport next){
        if(simd_all(viewport.pixels==next.pixels)&&viewport.scale==next.scale)return;
        viewport=next;
        shown.clear();
    }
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
    void start(){
        wanted.clear();
        models.clear();
        cursor=row=width=height=0;
    }
    V2 add(Rect r,const ArtifactRef& a,float roll,float turn,float zoom=1){
        V2 origin=viewport.pixel({r.x,r.y});
        V2 inset{origin.x-floorf(origin.x),origin.y-floorf(origin.y)};
        V2 size=V2{r.w,r.h}*viewport.scale;
        NSUInteger w=ceilf(inset.x+size.x),h=ceilf(inset.y+size.y);
        if(cursor&&cursor+w>ceilf(768*viewport.scale)){cursor=0;row=height;}
        Tile tile{cursor,row,w,h};
        cursor+=w;
        width=std::max(width,cursor);
        height=std::max(height,row+h);
        V2 center=inset+size*.5f;
        wanted.push_back({a->id,tile,center.x,center.y,r.w,r.h,roll,turn,a->edgeLoss(),zoom});
        models.push_back(a.get());
        return V2{float(tile.x),float(tile.y)}+inset;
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
            C tint=vertex.attrs==ContactLine?0xffffff:vertex.attrs==DamageLine?0xc1cacf:hex(light*albedo+V3{19,24,29}*rim+V3{6,6,9});
            V2 at=V2{v.cx,v.cy}+V2{p.x,-p.y}*(scale*viewport.scale);
            V2 pos=(at/V2{float(v.tile.w),float(v.tile.h)}-.5f)*V2{2,-2};
            projected.push_back({pos.x,pos.y,.5f-.95f*p.z/size.z,tint});
        }
    }
    id<MTLTexture> render(id<MTLDevice> device,id<MTLCommandBuffer> cmd,id<MTLTexture> fallback){
        if(wanted.empty()){
            samples=depth=sheet=nil;
            shown.clear();
            return fallback;
        }
        if(shown==wanted&&sheet)return sheet;
        if(!sheet||sheet.width!=width||sheet.height!=height){
            auto make=[&](MTLPixelFormat fmt,bool multi)->id<MTLTexture>{
                auto d=[MTLTextureDescriptor texture2DDescriptorWithPixelFormat:fmt
                        width:width height:height mipmapped:NO];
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
        if(projected.empty())return fallback;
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
        NSUInteger first=0;
        for(size_t i=0;i<wanted.size();i++){
            auto t=wanted[i].tile;
            NSUInteger count=models[i]->shape.v.size();
            if(!count)continue;
            // A zoomed workpiece must never bleed into a neighbouring slot.
            [pass setViewport:(MTLViewport){double(t.x),double(t.y),double(t.w),double(t.h),0,1}];
            [pass setScissorRect:(MTLScissorRect){t.x,t.y,t.w,t.h}];
            [pass drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:first vertexCount:count];
            first+=count;
        }
        [pass endEncoding];
        shown=wanted;
        return sheet;
    }
};
}
