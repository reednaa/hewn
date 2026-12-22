#pragma once
#include "LabelCache.hpp"
#import <Metal/Metal.h>
#include "Inspection.hpp"
#include "Sprites.hpp"

namespace sw {
struct Ink {
    struct Point { V2 pos,uv; uint32_t tint,start=0,pitch=0,pad=0; };
    static_assert(sizeof(Point)==32);
    enum Face { Body,Book,Mono };
    LabelCache lettering;
    std::vector<Point> vertices;
    Inspection inspector;
    std::array<std::vector<Rect>,itemCount+1> icons;
    std::array<std::vector<C>,itemCount+1> colors;
    id<MTLTexture> empty=nil;
    id<MTLBuffer> points=nil;
    id<MTLRenderPipelineState> pipeline=nil;
    Viewport viewport;
    V2 scale{},offset{};
    V2 hover{-1,-1};
    std::string fullLabel;
    V2 position(V2 p)const{return (p+offset-Viewport::center)*scale;}
    void resize(Viewport next){
        viewport=next;
        scale=viewport.ndcScale();
        inspector.resize(next);
    }
    static constexpr V2 white{};
    void init(id<MTLDevice> device,id<MTLLibrary> library){
        inspector.init(device,library);
        auto p=[MTLRenderPipelineDescriptor new];
        p.vertexFunction=[library newFunctionWithName:@"inkVertex"];
        p.fragmentFunction=[library newFunctionWithName:@"inkFragment"];
        auto a=p.colorAttachments[0];
        a.pixelFormat=MTLPixelFormatBGRA8Unorm;
        a.blendingEnabled=YES;
        a.sourceRGBBlendFactor=MTLBlendFactorSourceAlpha;
        a.sourceAlphaBlendFactor=MTLBlendFactorOne;
        a.destinationRGBBlendFactor=a.destinationAlphaBlendFactor=MTLBlendFactorOneMinusSourceAlpha;
        NSError* error=nil;
        pipeline=[device newRenderPipelineStateWithDescriptor:p error:&error];
        if(!pipeline)throw std::runtime_error(error.localizedDescription.UTF8String);
        lettering.device=device;
        auto desc=[MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatR8Unorm
                     width:1 height:1 mipmapped:NO];
        desc.usage=MTLTextureUsageShaderRead;
        empty=[device newTextureWithDescriptor:desc];
        for(int k=0;k<=itemCount;k++){
            Sprite image{Item(k)};
            for(int y=0;y<Sprite::n;y++)for(int x=0;x<Sprite::n;){
                C c=image.pixel(x,y);
                int j=x+1;
                while(j<Sprite::n&&image.pixel(j,y)==c)++j;
                if(c){
                    colors[k].push_back(c);
                    icons[k].push_back({float(x),float(y),float(j-x),1.f});
                }
                x=j;
            }
        }
        vertices.reserve(20000);
    }
    void emit(V2 a,V2 b,C c,float opacity,V2 uv,V2 end,uint32_t start=0,uint32_t pitch=0){
        uint32_t tint=c|(uint32_t(saturate(opacity)*255.f+.5f)<<24);
        Point p{a,uv,tint,start,pitch},q{{b.x,a.y},{end.x,uv.y},tint,start,pitch};
        Point t{b,end,tint,start,pitch},s{{a.x,b.y},{uv.x,end.y},tint,start,pitch};
        vertices.insert(vertices.end(),{p,q,t,p,t,s});
    }
    void quad(Rect r,C c,float opacity,V2 uv=white,V2 end=white){
        V2 a=position({r.x,r.y}),b=a+V2{r.w,r.h}*scale;
        emit(a,b,c,opacity,uv,end);
    }
    void fill(Rect r,C tint,float opacity=1){
        if(opacity>0&&r.w>0&&r.h>0)quad(r,tint,opacity);
    }
    void line(float x,float y,float w,float h,C c,float a=1.f){fill({x,y,w,h},c,a);}
    void bevel(Rect r,float offset,C c,float a=1.f){
        line(r.x+offset,r.y,r.w-offset*2,r.h,c,a);
        line(r.x,r.y+offset,offset,r.h-offset*2,c,a);
        line(r.x+r.w-offset,r.y+offset,offset,r.h-offset*2,c,a);
    }
    void preview(Rect r,const ArtifactRef& specimen,float roll=.65f,float turn=-.6f,float zoom=1){
        if(!specimen||specimen->shape.v.empty()||r.w<=0||r.h<=0)return;
        V2 uv=inspector.add({r.x+offset.x,r.y+offset.y,r.w,r.h},specimen,roll,turn,zoom);
        V2 a=position({r.x,r.y}),size{r.w,r.h};
        emit(a,a+size*scale,0xffffff,1,uv,uv+size*viewport.scale,UINT32_MAX,0);
    }
    void icon(Item item,float x,float y,float size,float opacity=1){
        int k=int(item);
        if(k<0||k>itemCount)return;
        float s=size/Sprite::n;
        x-=size*.5f;y-=size*.5f;
        for(int i=0;i<int(icons[k].size());i++){
            auto r=icons[k][i];
            fill({x+r.x*s,y+r.y*s,r.w*s,s},colors[k][i],opacity);
        }
    }
    float measure(const std::string& s,float size,Face font=Body,float track=0){
        return lettering.get(s,font,size,track,0).advance/viewport.scale;
    }
    void label(float x,float baseline,const std::string& s,float size,C color,Face font=Body,
               float align=0,float alpha=1,float track=0,float limit=0){
        if(s.empty()||alpha<=0)return;
        const auto& line=lettering.get(s,font,size,track,limit);
        if(line.shortened&&limit>0){
            Rect area{x+offset.x-align*limit,baseline+offset.y-size,limit,size*1.35f};
            if(area.contains(hover))fullLabel=s;
        }
        V2 pt=viewport.pixel(V2{x,baseline}+offset);
        V2 anchor{roundf(pt.x-align*line.advance)-line.left,roundf(pt.y)-line.up};
        V2 extent{float(line.pitch),float(line.height)};
        V2 ndc=V2{2,-2}/viewport.pixels;
        V2 a=(anchor-viewport.pixels*.5f)*ndc;
        emit(a,a+extent*ndc,color,alpha,{},extent,line.start,line.pitch);
    }
    // A field HUD often emits the same geometry for thousands of frames.
    // Keep the last immutable upload and replace it only on a change. Any
    // commands still reading an old upload retain it until completion.
    id<MTLTexture> prepare(id<MTLDevice> device,id<MTLCommandBuffer> cmd){
        if(vertices.empty())return nil;
        size_t bytes=vertices.size()*sizeof(Point);
        if(!points||points.length!=bytes||std::memcmp(points.contents,vertices.data(),bytes)){
            points=[device newBufferWithBytes:vertices.data() length:bytes options:MTLResourceStorageModeShared];
            if(!points)throw std::runtime_error("HUD vertex upload failed");
        }
        lettering.reserve(1);
        return inspector.render(device,cmd,empty);
    }
    void draw(id<MTLRenderCommandEncoder> pass,id<MTLTexture> cards)const{
        [pass setRenderPipelineState:pipeline];
        [pass setVertexBuffer:points offset:0 atIndex:0];
        [pass setFragmentBuffer:lettering.bytes offset:0 atIndex:0];
        [pass setFragmentTexture:cards atIndex:1];
        [pass drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:vertices.size()];
    }
    // Temporal resolve also writes history. Keep its second color attachment
    // out of this single-target pipeline.
    void encode(id<MTLDevice> device,id<MTLCommandBuffer> cmd,id<MTLTexture> dst){
        auto cards=prepare(device,cmd);
        if(!cards)return;
        auto rp=[MTLRenderPassDescriptor renderPassDescriptor];
        rp.colorAttachments[0].texture=dst;
        rp.colorAttachments[0].loadAction=MTLLoadActionLoad;
        rp.colorAttachments[0].storeAction=MTLStoreActionStore;
        auto pass=[cmd renderCommandEncoderWithDescriptor:rp];
        pass.label=@"Field interface";
        draw(pass,cards);
        [pass endEncoding];
    }
};
}
