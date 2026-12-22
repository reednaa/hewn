#pragma once
#import <Cocoa/Cocoa.h>
#import <MetalKit/MetalKit.h>
#include "World.hpp"
#include <chrono>
#include <stdexcept>

namespace sw {
inline double seconds(){
    return std::chrono::duration<double>(std::chrono::steady_clock::now().time_since_epoch()).count();
}
inline V4 vec4(V3 v,float w=0){return {v.x,v.y,v.z,w};}
struct Uniforms {
    V4 eye, right, top, axis;
    V4 sun, screen, lightX, lightY;
    std::array<V3,6> lights;
    V4 observer,paint;
};
struct Geometry {
    id<MTLBuffer> vertices=nil;
    int count=0;
    int revision=0;
    void set(id<MTLDevice> device,const Mesh& mesh){
        count=int(mesh.v.size());
        if(count){
            vertices=[device newBufferWithBytes:mesh.v.data() length:count*sizeof(Vertex) options:MTLResourceStorageModeShared];
            if(!vertices)throw std::runtime_error("Vertex allocation failed");
        }
    }
    void draw(id<MTLRenderCommandEncoder> e)const{
        if (!count)return;
        [e setVertexBuffer:vertices offset:0 atIndex:0];
        [e drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:count];
    }
};
#include "RaySun.hpp"
struct Renderer {
    RaySun rays;
    id<MTLDevice> device=MTLCreateSystemDefaultDevice();
    id<MTLCommandQueue> queue=nil;
    id<MTLLibrary> shaders=nil;
    id<MTLRenderPipelineState> skyPS=nil,surfacePS=nil,shadowPS=nil,localPS=nil,compositePS=nil;
    id<MTLTexture> shadow=nil,localShadow=nil,reflection=nil,mirrorDepth=nil,color=nil;
    bool shadowDirty=true,fixedDirty=true;
    id<MTLTexture> fine=nil;
    int anchoredStart=0;
    V3 lastSun{};
    static constexpr int atlas=3072;
    static constexpr MTLPixelFormat hdr=MTLPixelFormatRGBA16Float;
    id<MTLDepthStencilState> less=nil;
    id<MTLTexture> depth=nil;
    Geometry terrain, objects,moving;
    id<MTLComputePipelineState> brightPS=nil;
    id<MTLTexture> glow=nil;
    int look=1,inspect=0;
    id<MTLBuffer> stems=nil,retained=nil;
    id<MTLRenderPipelineState> meadowPS=nil,meadowLightPS=nil;
    int lastGrass=-1,stemCount=0;
    std::array<Geometry,Bed::across*Bed::down> edits{};
    id<MTLBuffer> supports=nil;
    int lastBed=-1;
    int triangles()const{
        int vertices=terrain.count+objects.count;
        for(auto& g:edits)vertices+=g.count;
        return vertices/3+stemCount*6;
    }
    void sync(const World& w){
        if(lastGrass!=w.meadow.revision&&stemCount){
            retained=[device newBufferWithBytes:w.meadow.retained.data() length:stemCount*sizeof(float) options:MTLResourceStorageModeShared];
            lastGrass=w.meadow.revision;
            shadowDirty=true;
        }
        if(lastBed==w.bed.revision)return;
        for(size_t j=0;j<edits.size();j++){
            const auto& patch=w.bed.patches[j];
            if(edits[j].revision==patch.revision)continue;
            edits[j].set(device,patch.mesh);
            edits[j].revision=patch.revision;
        }
        shadowDirty=true;
        lastBed=w.bed.revision;
        supports=[device newBufferWithBytes:w.bed.supports.data() length:sizeof(V2)*w.bed.supports.size() options:MTLResourceStorageModeShared];
    }
    void sceneDraw(id<MTLRenderCommandEncoder> e,bool staticOnly=false,bool bedPass=false)const{
        [e setVertexBuffer:supports offset:0 atIndex:2];
        if(staticOnly&&fine){
            [e setVertexBuffer:objects.vertices offset:0 atIndex:0];
            if(!bedPass){
                [e drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:anchoredStart];
                terrain.draw(e);
                return;
            }
            [e drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:anchoredStart vertexCount:objects.count-anchoredStart];
            for(auto& g:edits)g.draw(e);
        }else{
            terrain.draw(e);
            for(auto& g:edits)g.draw(e);
            objects.draw(e);
        }
        if(!staticOnly)moving.draw(e);
        if(stemCount){
            [e setRenderPipelineState:staticOnly?meadowLightPS:meadowPS];
            [e setVertexBuffer:stems offset:0 atIndex:0];
            [e setVertexBuffer:retained offset:0 atIndex:3];
            [e drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:18 instanceCount:stemCount];
        }
    }
    int width,height;
    static constexpr MTLPixelFormat pixel=MTLPixelFormatBGRA8Unorm;
    id<MTLRenderPipelineState> pipeline(NSString* vertex,NSString* frag, MTLPixelFormat format=hdr, bool z=true) {
        MTLRenderPipelineDescriptor *d=[MTLRenderPipelineDescriptor new];
        d.vertexFunction=[shaders newFunctionWithName:vertex];
        if(frag)d.fragmentFunction=[shaders newFunctionWithName:frag];
        d.colorAttachments[0].pixelFormat=format;
        if(z)d.depthAttachmentPixelFormat=MTLPixelFormatDepth32Float;
        NSError *err=nil;
        auto ps=[device newRenderPipelineStateWithDescriptor:d error:&err];
        if(!ps)throw std::runtime_error(err.localizedDescription.UTF8String);
        return ps;
    }
    id<MTLTexture> texture(int w,int h,MTLPixelFormat format,bool shared=false){
        auto td=[MTLTextureDescriptor texture2DDescriptorWithPixelFormat:format width:w height:h mipmapped:NO];
        td.usage=MTLTextureUsageRenderTarget|MTLTextureUsageShaderRead;
        td.storageMode=shared?MTLStorageModeShared:MTLStorageModePrivate;
        auto t=[device newTextureWithDescriptor:td];
        if(!t) throw std::runtime_error("Texture allocation failed");
        return t;
    }
    Renderer(int w,int h,int method):width(w),height(h){
        if(!device)throw std::runtime_error("No Metal device available. Run from a local Mac user session.");
        queue=[device newCommandQueue];
        NSError *err=nil;
        NSString *code=[NSString stringWithContentsOfFile:@"Shaders/World.metal" encoding:NSUTF8StringEncoding error:&err];
        if(!code)throw std::runtime_error(err.localizedDescription.UTF8String);
        for(NSString *part in @[@"Pigment.metal",@"Light.metal",@"Weather.metal",@"Meadow.metal",@"RaySun.metal"]){
            NSString *source=[NSString stringWithContentsOfFile:[@"Shaders" stringByAppendingPathComponent:part] encoding:NSUTF8StringEncoding error:&err];
            if(!source)throw std::runtime_error(err.localizedDescription.UTF8String);
            NSString *line=[NSString stringWithFormat:@"#include \"%@\"",part];
            code=[code stringByReplacingOccurrencesOfString:line withString:source];
        }
        code=[NSString stringWithFormat:@"#define SUN_MODE %d\n#define SPLIT %d\n%@",method==5?0:method,method==5,code];
        shaders=[device newLibraryWithSource:code options:nil error:&err];
        if(!shaders)throw std::runtime_error(err.localizedDescription.UTF8String);
        rays.initialize(device,shaders,method==5?0:method);
        meadowPS=pipeline(@"meadow",@"surface");
        meadowLightPS=pipeline(@"meadowLight",nil,MTLPixelFormatInvalid);
        skyPS=pipeline(@"full",@"sky");
        surfacePS=pipeline(@"geometry",@"surface");
        shadowPS=pipeline(@"lightSpace",nil,MTLPixelFormatInvalid);
        localPS=pipeline(@"nearSpace",nil,MTLPixelFormatInvalid);
        compositePS=pipeline(@"full",@"composite",pixel,false);
        brightPS=[device newComputePipelineStateWithFunction:[shaders newFunctionWithName:@"extractLight"] error:&err];
        if(!brightPS)throw std::runtime_error(err.localizedDescription.UTF8String);
        auto bloom=[MTLTextureDescriptor texture2DDescriptorWithPixelFormat:hdr width:w/4 height:h/4 mipmapped:YES];
        bloom.storageMode=MTLStorageModePrivate;
        bloom.usage=MTLTextureUsageShaderRead|MTLTextureUsageShaderWrite;
        glow=[device newTextureWithDescriptor:bloom];
        auto ds=[MTLDepthStencilDescriptor new];
        ds.depthCompareFunction=MTLCompareFunctionLessEqual;
        ds.depthWriteEnabled=YES;
        less=[device newDepthStencilStateWithDescriptor:ds];
        depth=texture(w,h,MTLPixelFormatDepth32Float);
        color=texture(w,h,hdr);
        if(method==5){
            shadow=texture(2304,2304,MTLPixelFormatDepth32Float);
            fine=texture(2016,2016,MTLPixelFormatDepth32Float);
        }else shadow=texture(atlas,atlas,MTLPixelFormatDepth32Float);
        localShadow=texture(512,512,MTLPixelFormatDepth32Float);
        reflection=texture(w/2,h/2,hdr);
        mirrorDepth=texture(w/2,h/2,MTLPixelFormatDepth32Float);
    }
    void upload(World& w){
        shadowDirty=true;
        terrain.set(device,w.land);
        fixedDirty=true;
        if(fine){
            // Stable grouping by support anchor lets us reuse the foreground
            // vertex buffer for the two light passes without extra indices.
            Mesh m;
            m.v.reserve(w.props.v.size());
            for(auto v:w.props.v)if(!(v.attrs>>16))m.v.push_back(v);
            anchoredStart=int(m.v.size());
            for(auto v:w.props.v)if(v.attrs>>16)m.v.push_back(v);
            objects.set(device,m);
        }else objects.set(device,w.props);
        for(auto& g:edits)g.revision=0;
        lastBed=lastGrass=-1;
        stemCount=int(w.meadow.stems.size());
        if(stemCount)stems=[device newBufferWithBytes:w.meadow.stems.data() length:stemCount*sizeof(Stem) options:MTLResourceStorageModeShared];
        sync(w);
        rays.partition(w);
    }
    Uniforms uniforms(const World& w,Eye eye,float time)const{
        float f=1.f/tanf(.5f*eye.fov*pi/180.f);
        V3 lx=unit(cross(Y,w.sun)),ly=cross(w.sun,lx);
        return {vec4(eye.p,time),vec4(eye.right(),f*height/width),vec4(eye.top(),f),vec4(eye.forward()),
                vec4(w.sun,float(w.scene)),V4{float(width),float(height),0,0},
                vec4(lx/39.f),vec4(ly/39.f),w.lights,vec4(eye.p,float(moving.count>0)),V4{float(look),float(inspect),w.meadow.clock,float(w.study)}};
    }
    void drawScene(id<MTLCommandBuffer> cmd,Uniforms u,bool mirror){
        if(mirror){
            u.eye.y*=-1; u.top.y*=-1; u.axis.y*=-1;
            u.axis.w=1;
        }
        auto rp=[MTLRenderPassDescriptor renderPassDescriptor];
        auto a=rp.colorAttachments[0];
        a.texture=mirror?reflection:color;
        a.loadAction=MTLLoadActionDontCare;
        a.storeAction=MTLStoreActionStore;
        rp.depthAttachment.texture=mirror?mirrorDepth:depth;
        rp.depthAttachment.loadAction=MTLLoadActionClear;
        rp.depthAttachment.clearDepth=1;
        rp.depthAttachment.storeAction=mirror?MTLStoreActionDontCare:MTLStoreActionStore;
        auto e=[cmd renderCommandEncoderWithDescriptor:rp];
        e.label=mirror?@"Reflection":@"Opaque";
        [e setVertexBytes:&u length:sizeof(u) atIndex:1];
        [e setFragmentBytes:&u length:sizeof(u) atIndex:1];
        [e setFragmentTexture:shadow atIndex:0];
        if(fine)[e setFragmentTexture:fine atIndex:6];
        [e setFragmentTexture:localShadow atIndex:4];
        [e setDepthStencilState:less];
        [e setRenderPipelineState:surfacePS];
        rays.bind(e);
        sceneDraw(e);
        [e setRenderPipelineState:skyPS];
        [e drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:3];
        [e endEncoding];
    }
    id<MTLCommandBuffer> render(const World& w,Eye eye,float time,id<MTLTexture> dst){
        sync(w);
        moving.set(device,w.moving);
        auto u=uniforms(w,eye,time);
        rays.prepare(*this,w,u);
        id<MTLCommandBuffer> cmd=[queue commandBuffer];
        if(!simd_equal(w.sun,lastSun)){fixedDirty=shadowDirty=true;lastSun=w.sun;}
        for(int pass=0;pass<=(fine?1:0);pass++){
            bool staticMap=fine&&pass==0;
            if(staticMap?!fixedDirty:!shadowDirty)continue;
            auto rp=[MTLRenderPassDescriptor renderPassDescriptor];
            rp.depthAttachment.texture=pass?fine:shadow;
            rp.depthAttachment.loadAction=MTLLoadActionClear;
            rp.depthAttachment.clearDepth=1;
            rp.depthAttachment.storeAction=MTLStoreActionStore;
            auto e=[cmd renderCommandEncoderWithDescriptor:rp];
            e.label=@"Sunlight";
            [e setDepthStencilState:less];
            [e setRenderPipelineState:shadowPS];
            auto light=u;
            light.screen.z=pass;
            [e setVertexBytes:&light length:sizeof(light) atIndex:1];
            [e setDepthBias:pass?.000005f:.000024f slopeScale:pass?.83f:1.15f clamp:.0015f];
            sceneDraw(e,true,pass);
            [e endEncoding];
            if(staticMap)fixedDirty=false;else shadowDirty=false;
        }
        if(moving.count){
            auto rp=[MTLRenderPassDescriptor renderPassDescriptor];
            rp.depthAttachment.texture=localShadow;
            rp.depthAttachment.loadAction=MTLLoadActionClear;
            rp.depthAttachment.clearDepth=1;
            rp.depthAttachment.storeAction=MTLStoreActionStore;
            auto e=[cmd renderCommandEncoderWithDescriptor:rp];
            e.label=@"Moving shadows";
            [e setDepthStencilState:less];
            [e setRenderPipelineState:localPS];
            [e setVertexBytes:&u length:sizeof(u) atIndex:1];
            [e setDepthBias:0.00003f slopeScale:1.34f clamp:.0015f];
            moving.draw(e);
            [e endEncoding];
        }
        drawScene(cmd,u,true);
        drawScene(cmd,u,false);
        if(look>=2&&!inspect){
            auto compute=[cmd computeCommandEncoder];
            compute.label=@"Highlights";
            [compute setComputePipelineState:brightPS];
            [compute setTexture:color atIndex:0];
            [compute setTexture:glow atIndex:1];
            [compute dispatchThreads:MTLSizeMake(glow.width,glow.height,1) threadsPerThreadgroup:MTLSizeMake(8,8,1)];
            [compute endEncoding];
            auto blit=[cmd blitCommandEncoder];
            [blit generateMipmapsForTexture:glow];
            [blit endEncoding];
        }
        auto rp=[MTLRenderPassDescriptor renderPassDescriptor];
        auto a=rp.colorAttachments[0];
        a.texture=dst;
        a.loadAction=MTLLoadActionDontCare;
        a.storeAction=MTLStoreActionStore;
        auto e=[cmd renderCommandEncoderWithDescriptor:rp];
        e.label=@"Water and finish";
        [e setRenderPipelineState:compositePS];
        [e setFragmentBytes:&u length:sizeof(u) atIndex:1];
        [e setFragmentTexture:shadow atIndex:0];
        if(fine)[e setFragmentTexture:fine atIndex:6];
        [e setFragmentTexture:localShadow atIndex:4];
        [e setFragmentTexture:color atIndex:1];
        [e setFragmentTexture:depth atIndex:2];
        [e setFragmentTexture:reflection atIndex:3];
        [e setFragmentTexture:glow atIndex:5];
        [e drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:3];
        [e endEncoding];
        return cmd;
    }
    std::vector<unsigned char> read(id<MTLTexture> t)const{
        std::vector<unsigned char> bytes(width*height*4);
        [t getBytes:bytes.data() bytesPerRow:width*4 fromRegion:MTLRegionMake2D(0,0,width,height) mipmapLevel:0];
        return bytes;
    }
    void png(id<MTLTexture> t,const char *path)const {
        auto data=read(t);
        for(size_t k=0;k<data.size();k+=4)std::swap(data[k],data[k+2]);
        unsigned char* p=data.data();
        auto img=[[NSBitmapImageRep alloc] initWithBitmapDataPlanes:&p pixelsWide:width pixelsHigh:height bitsPerSample:8 samplesPerPixel:4 hasAlpha:YES isPlanar:NO colorSpaceName:NSDeviceRGBColorSpace bytesPerRow:width*4 bitsPerPixel:32];
        auto out=[img representationUsingType:NSBitmapImageFileTypePNG properties:@{}];
        if(![out writeToFile:[NSString stringWithUTF8String:path] atomically:YES])
            throw std::runtime_error("Could not write PNG");
    }
};
}
