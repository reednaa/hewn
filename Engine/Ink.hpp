#pragma once
#import <CoreText/CoreText.h>
#import <Metal/Metal.h>
#include "Inspection.hpp"
#include "Sprites.hpp"

namespace sw {
struct Ink {
    struct Point { V2 pos,uv; uint32_t tint,pad=0; };
    static_assert(sizeof(Point)==24);
    static constexpr int cols=16,rows=6,cell=72,fonts=3;
    static constexpr int atlasW=cols*cell,atlasH=rows*fonts*cell;
    enum Face { Body,Book,Mono };
    float advance[fonts][96]{};
    std::vector<Point> vertices;
    Inspection inspector;
    std::array<std::vector<Rect>,itemCount+1> icons;
    std::array<std::vector<C>,itemCount+1> colors;
    id<MTLTexture> type=nil;
    id<MTLRenderPipelineState> pipeline=nil;
    V2 scale{};
    static constexpr V2 white{.5f/atlasW,.5f/atlasH};
    void init(id<MTLDevice> device,id<MTLLibrary> library,int width,int height){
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
        float s=std::min(width/Interface::width,height/Interface::height);
        scale={s*2.f/width,-s*2.f/height};
        auto desc=[MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatR8Unorm
            width:atlasW height:atlasH mipmapped:NO];
        desc.usage=MTLTextureUsageShaderRead;
        desc.storageMode=MTLStorageModeShared;
        type=[device newTextureWithDescriptor:desc];
        std::vector<uint8_t> bytes(atlasW*atlasH,0);
        CGColorSpaceRef space=CGColorSpaceCreateDeviceGray();
        auto ctx=CGBitmapContextCreate(bytes.data(),atlasW,atlasH,8,atlasW,space,kCGImageAlphaNone);
        CGColorSpaceRelease(space);
        if(!type||!ctx)throw std::runtime_error("Could not create the HUD atlas");
        CGContextSetGrayFillColor(ctx,1,1);
        CGContextSetShouldSmoothFonts(ctx,false);
        CGContextSetShouldAntialias(ctx,true);
        auto names=std::array{CFSTR("AvenirNext-DemiBold"),CFSTR("Georgia-Bold"),CFSTR("Menlo-Bold")};
        for(int f=0;f<fonts;f++){
            auto font=CTFontCreateWithName(names[f],48,nullptr);
            for(int k=0;k<96;k++){
                UniChar ch=UniChar(k+32);
                CGGlyph glyph;
                CTFontGetGlyphsForCharacters(font,&ch,&glyph,1);
                CGSize sz{};
                CTFontGetAdvancesForGlyphs(font,kCTFontOrientationHorizontal,&glyph,&sz,1);
                advance[f][k]=float(sz.width);
                CGPoint pos=CGPointMake((k%cols)*cell+7,atlasH-((k/cols)+rows*f)*cell-51);
                CTFontDrawGlyphs(font,&glyph,&pos,1,ctx);
            }
            CFRelease(font);
        }
        CGContextRelease(ctx);
        bytes[0]=bytes[1]=bytes[atlasW]=bytes[atlasW+1]=255;
        [type replaceRegion:MTLRegionMake2D(0,0,atlasW,atlasH) mipmapLevel:0 withBytes:bytes.data() bytesPerRow:atlasW];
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
    void quad(Rect r,C c,float opacity,V2 uv=white,V2 end=white){
        V2 a=(V2{r.x,r.y}-V2{640,360})*scale,b=a+V2{r.w,r.h}*scale;
        uint32_t tint=c|(uint32_t(saturate(opacity)*255.f+.5f)<<24);
        Point p{a,uv,tint},q{{b.x,a.y},{end.x,uv.y},tint},t{b,end,tint},s{{a.x,b.y},{uv.x,end.y},tint};
        vertices.insert(vertices.end(),{p,q,t,p,t,s});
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
        inspector.add(r,specimen,roll,turn,zoom);
        V2 dims{Interface::width,Interface::height};
        V2 a=V2{r.x,r.y}/dims,b=a+V2{r.w,r.h}/dims;
        a.x=-a.x;b.x=-b.x;
        quad(r,0xffffff,1.f,a,b);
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
    static int index(char c){return c>=32&&c<=126?c-32:0;}
    float measure(const std::string& s,float size,Face font=Body,float track=0)const{
        float w=0;
        for(auto ch:s)w+=advance[font][index(ch)]*size/48+track;
        return std::max(0.f,w-track);
    }
    void label(float x,float baseline,const std::string& s,float size,C color,Face font=Body,
               float align=0,float alpha=1,float track=0,float limit=0){
        float w=measure(s,size,font,track);
        if(limit>0&&w>limit){
            size*=limit/w;
            w=measure(s,size,font,track);
        }
        x-=align*w;
        float r=size/48.f;
        for(auto ch:s){
            int k=index(ch);
            if(k>0){
                V2 uv=V2{float(k%cols),float(k/cols+font*rows)}*cell;
                V2 dims{float(atlasW),float(atlasH)};
                quad({x-7*r,baseline-51*r,cell*r,cell*r},color,alpha,uv/dims,(uv+cell)/dims);
            }
            x+=r*advance[font][k]+track;
        }
    }
    void encode(id<MTLDevice> device,id<MTLCommandBuffer> cmd,id<MTLTexture> dst){
        if(vertices.empty())return;
        auto buffer=[device newBufferWithBytes:vertices.data() length:vertices.size()*sizeof(Point)
                  options:MTLResourceStorageModeShared];
        if(!buffer)throw std::runtime_error("HUD vertex upload failed");
        auto cards=inspector.render(device,cmd,type);
        auto rp=[MTLRenderPassDescriptor renderPassDescriptor];
        rp.colorAttachments[0].texture=dst;
        rp.colorAttachments[0].loadAction=MTLLoadActionLoad;
        rp.colorAttachments[0].storeAction=MTLStoreActionStore;
        auto pass=[cmd renderCommandEncoderWithDescriptor:rp];
        pass.label=@"Field interface";
        [pass setRenderPipelineState:pipeline];
        [pass setVertexBuffer:buffer offset:0 atIndex:0];
        [pass setFragmentTexture:type atIndex:0];
        [pass setFragmentTexture:cards atIndex:1];
        [pass drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:vertices.size()];
        [pass endEncoding];
    }
};
}
