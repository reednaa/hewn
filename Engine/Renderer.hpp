#pragma once
#import <Cocoa/Cocoa.h>
#import <MetalKit/MetalKit.h>
#include "World.hpp"
#include "Visibility.hpp"
#include "DistantGround.hpp"
#include "HUD.hpp"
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
    V4 observer,paint,quality;
};
struct Geometry {
    id<MTLBuffer> vertices=nil;
    int count=0;
    int revision=0;
    Bounds bounds;
    Batches batches;
    std::vector<std::pair<int,int>> bent;
    void group(id<MTLDevice> device,const Mesh& mesh,bool anchored=false){
        count=int(mesh.v.size());
        if(!count){vertices=nil;batches.groups.clear();return;}
        vertices=[device newBufferWithLength:size_t(count)*sizeof(Vertex) options:MTLResourceStorageModeShared];
        if(!vertices)throw std::runtime_error("Geometry allocation failed");
        batches.group(mesh,static_cast<Vertex*>(vertices.contents),anchored);
    }
    void append(id<MTLDevice> device,const Mesh& mesh,int generation){
        int next=int(mesh.v.size());
        if(revision==generation&&count==next)return;
        if(!next){count=0;revision=generation;vertices=nil;return;}
        size_t limit=size_t(next)*sizeof(Vertex);
        if(revision!=generation||!vertices||vertices.length<limit||count>next){
            vertices=[device newBufferWithLength:std::max<size_t>(65536,2*limit) options:MTLResourceStorageModeShared];
            if(!vertices)throw std::runtime_error("Debris allocation failed");
            count=0;
        }
        // Commands already submitted address only [0,count).
        memcpy(static_cast<Vertex*>(vertices.contents)+count,mesh.v.data()+count,(next-count)*sizeof(Vertex));
        revision=generation;
        count=next;
    }
    void trees(id<MTLDevice> device,const Forest& forest,bool rooted){
        int first=rooted?0:forest.rootVertices;
        int end=rooted?forest.rootVertices:int(forest.standing.v.size());
        const auto& mesh=forest.standing;
        count=end-first;
        batches.groups.clear();
        if(!count){vertices=nil;return;}
        vertices=[device newBufferWithBytes:mesh.v.data()+first length:count*sizeof(Vertex)
                  options:MTLResourceStorageModeShared];
        if(!vertices)throw std::runtime_error("Tree allocation failed");
        for(auto& span:forest.spans)if((span.tree>=0)==rooted){
            Bounds box;
            for(int k=span.first;k<span.end;k++)box.include(mesh.v[k]);
            batches.groups.push_back({box,span.first-first,span.end-span.first});
        }
    }
    void set(id<MTLDevice> device,const Mesh& mesh){
        count=int(mesh.v.size());
        if(count){
            vertices=[device newBufferWithBytes:mesh.v.data() length:count*sizeof(Vertex) options:MTLResourceStorageModeShared];
            if(!vertices)throw std::runtime_error("Vertex allocation failed");
        }
    }
    void draw(id<MTLRenderCommandEncoder> e,const Frustum* view=nullptr,bool dynamic=false)const{
        if (!count)return;
        [e setVertexBuffer:vertices offset:0 atIndex:0];
        auto run=[&](int first,int end){
            if(first<end)[e drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:first vertexCount:end-first];
        };
        auto visible=[&](int start,int n){
            int end=start+n;
            if(dynamic)for(auto [lo,hi]:bent){
                if(hi<=start)continue;
                if(lo>=end)break;
                run(start,lo);
                start=hi;
            }
            run(start,end);
        };
        if(view&&!batches.groups.empty())batches.visit(*view,visible);
        else visible(0,count);
    }
};
struct Renderer {
    HUD hud;
    id<MTLDevice> device=MTLCreateSystemDefaultDevice();
    id<MTLCommandQueue> queue=nil;
    id<MTLLibrary> shaders=nil;
    id<MTLRenderPipelineState> skyPS=nil,surfacePS=nil,shadowPS=nil,localPS=nil,compositePS=nil;
    id<MTLTexture> shadow=nil,localShadow=nil,reflection=nil,mirrorDepth=nil,color=nil;
    bool shadowDirty=true,fixedDirty=true,culling=true;
    id<MTLTexture> fine=nil;
    V3 lastSun{};
    static constexpr MTLPixelFormat hdr=MTLPixelFormatRGBA16Float;
    id<MTLDepthStencilState> less=nil;
    id<MTLTexture> depth=nil;
    Geometry terrain,objects,anchored,moving,litter,forest,downwood,fragments,pickups,structures,baskets;
    int lastStructure=-1,lastStone=-1;
    void syncMineral(const World& w){
        if(lastStone==w.stoneDamage.revision)return;
        Mesh fixed,attached;
        fixed.v.reserve(w.props.v.size());
        for(auto& v:w.props.v){
            uint32_t anchor=v.attrs>>16;
            if(anchor&&w.meadow.flowers.stem(anchor)>=0)continue;
            (anchor?attached:fixed).v.push_back(v);
        }
        objects.group(device,fixed);
        anchored.group(device,attached,true);
        lastStone=w.stoneDamage.revision;
        fixedDirty=shadowDirty=true;
    }
    Batches grassBatches;
    std::vector<int> order;
    id<MTLComputePipelineState> brightPS=nil;
    id<MTLTexture> glow=nil;
    int look=1,inspect=0;
    id<MTLBuffer> stems=nil,retained=nil;
    id<MTLRenderPipelineState> meadowPS=nil,meadowLightPS=nil;
    int lastGrass=-1,stemCount=0;
    static constexpr int patchCount=Bed::across*Bed::down;
    std::array<Geometry,patchCount> edits{};
    Geometry horizon;
    std::array<Cluster,patchCount> farPatch{};
    std::array<bool,patchCount> detail{};
    V2 shadowCenter{};
    void baseGround(const Bed& bed){
        std::array<Mesh,6> bands;
        Bed::parallel(patchCount,[&](int slot,int start,int end){
            DistantGround lod;
            auto& strip=bands[slot];
            strip.v.reserve((end-start)*980);
            for(int i=start;i<end;i++){
                auto& q=farPatch[i];
                q={};q.start=int(strip.v.size());
                lod.patch(strip,bed,i);
                q.count=int(strip.v.size())-q.start;
                for(auto& v:bed.patches[i].mesh.v)q.bounds.include(v);
                edits[i]=Geometry{};
                detail[i]=q.count==0;
            }
        });
        horizon.count=0;
        for(auto& m:bands)horizon.count+=int(m.v.size());
        if(!horizon.count)return;
        horizon.vertices=[device newBufferWithLength:size_t(horizon.count)*sizeof(Vertex) options:MTLResourceStorageModeShared];
        if(!horizon.vertices)throw std::runtime_error("Terrain allocation failed");
        auto* target=static_cast<Vertex*>(horizon.vertices.contents);
        int offset=0;
        for(auto& m:bands)if(!m.v.empty()){
            std::copy(m.v.begin(),m.v.end(),target+offset);
            offset+=int(m.v.size());
        }
        offset=0;
        for(auto& q:farPatch){q.start=offset;offset+=q.count;}
    }
    void focusGround(const World& w,V3 eye){
        // Keep the detailed sun map centred on play even at valley edges.
        V2 focus{roundf(eye.x/4)*4.f,roundf(eye.z/4)*4.f};
        if(!simd_equal(shadowCenter,focus)){shadowCenter=focus;shadowDirty=true;}
        for(int j=0;j<patchCount;j++){
            auto& patch=w.bed.patches[j];
            auto& g=edits[j];
            auto& box=farPatch[j].bounds;
            V2 range=eye.xz-simd_clamp(eye.xz,box.lo.xz,box.hi.xz);
            detail[j]=!farPatch[j].count||patch.revision!=1||simd_length_squared(range)<sq(6.75f);
            if(!detail[j]||g.revision==patch.revision)continue;
            g.set(device,patch.mesh);
            g.revision=patch.revision;
            if(patch.revision!=1){
                box=Bounds{};
                for(auto& v:patch.mesh.v)box.include(v);
            }
        }
    }
    void drawGround(id<MTLRenderCommandEncoder> e,const Frustum* view)const{
        if(horizon.count){
            [e setVertexBuffer:horizon.vertices offset:0 atIndex:0];
            int start=0,count=0;
            auto flush=[&](){
                if(count)[e drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:start vertexCount:count];
                count=0;
            };
            for(int j=0;j<patchCount;j++){
                auto& q=farPatch[j];
                if(detail[j]||(view&&!view->sees(q.bounds))){flush();continue;}
                if(!count)start=q.start;
                count+=q.count;
            }
            flush();
        }
        for(int j=0;j<patchCount;j++)
            if(detail[j]&&(!view||view->sees(farPatch[j].bounds)))edits[j].draw(e);
    }
    id<MTLBuffer> supports=nil,anchors=nil;
    int lastBed=-1;
    int triangles()const{
        int vertices=terrain.count+objects.count+anchored.count+forest.count+downwood.count+fragments.count+pickups.count+structures.count+baskets.count;
        for(int j=0;j<patchCount;j++)vertices+=detail[j]?edits[j].count:farPatch[j].count;
        return vertices/3+stemCount*6;
    }
    void sync(const World& w){
        syncMineral(w);
        litter.append(device,w.litter.mesh,w.litter.revision);
        auto refresh=[&](Geometry& g,const Mesh& mesh,int revision){
            if(g.revision!=revision){
                g.set(device,mesh);
                g.revision=revision;
                fixedDirty=true;
            }
        };
        if(forest.revision!=w.forest.rootRevision){
            forest.trees(device,w.forest,true);
            forest.revision=w.forest.rootRevision;
            fixedDirty=true;
        }
        if(downwood.revision!=w.forest.revision){
            downwood.trees(device,w.forest,false);
            downwood.revision=w.forest.revision;
            fixedDirty=true;
        }
        // Suppress the still copy of a touched crown while its actual
        // bent vertices are submitted through the dynamic geometry pass.
        forest.bent.clear();downwood.bent.clear();
        for(auto& s:w.forest.spans)if(w.forest.stirring(s)){
            bool rooted=s.tree>=0;
            int base=rooted?0:w.forest.rootVertices;
            (rooted?forest:downwood).bent.emplace_back(s.first-base,s.end-base);
        }
        fragments.append(device,w.forest.debris.landed,w.forest.debris.generation);
        refresh(pickups,w.survival.mesh,w.survival.revision);
        refresh(baskets,w.storage.mesh,w.storage.revision);
        refresh(structures,w.housing.solids,w.housing.revision);
        if(lastGrass!=w.meadow.revision&&stemCount){
            retained=[device newBufferWithLength:stemCount*sizeof(GrassPose) options:MTLResourceStorageModeShared];
            if(!retained)throw std::runtime_error("Meadow allocation failed");
            auto *dst=static_cast<GrassPose*>(retained.contents);
            for(int i=0;i<stemCount;i++)dst[i]=w.meadow.pose(order[i]);
            lastGrass=w.meadow.revision;
            shadowDirty=true;
        }
        if(lastBed==w.bed.revision&&lastStructure==w.structureRevision)return;
        lastStructure=w.structureRevision;
        shadowDirty=true;
        lastBed=w.bed.revision;
        const auto& data=w.supportMask.empty()?w.bed.supports:w.supportMask;
        supports=[device newBufferWithBytes:data.data() length:sizeof(V2)*data.size() options:MTLResourceStorageModeShared];
        if(!w.anchorCells.empty()){
            anchors=[device newBufferWithLength:sizeof(V2)*w.anchorCells.size() options:MTLResourceStorageModeShared];
            auto* dst=static_cast<V2*>(anchors.contents);
            for(uint32_t k=1;k<=w.anchorCells.size();k++)*dst++=w.anchorSupport(k);
        }else anchors=supports;
    }
    enum class Pass { Static, Editable, Opaque };
    void sceneDraw(id<MTLRenderCommandEncoder> e,Pass pass,bool ms=false,const Frustum* view=nullptr)const{
        [e setVertexBuffer:supports offset:0 atIndex:2];
        if(pass!=Pass::Editable){
            terrain.draw(e,view);
            objects.draw(e,view);
            forest.draw(e,view,pass==Pass::Opaque);
            downwood.draw(e,view,pass==Pass::Opaque);
            pickups.draw(e);
            structures.draw(e);
            baskets.draw(e);
        }
        if(pass==Pass::Static)return;
        drawGround(e,view);
        [e setVertexBuffer:anchors offset:0 atIndex:2];
        anchored.draw(e,view);
        [e setVertexBuffer:supports offset:0 atIndex:2];
        if(pass==Pass::Opaque){
            litter.draw(e);
            fragments.draw(e);
            moving.draw(e);
        }
        if(stemCount){
            [e setRenderPipelineState:pass==Pass::Editable?meadowLightPS:(ms?msMeadow:meadowPS)];
            [e setVertexBuffer:stems offset:0 atIndex:0];
            [e setVertexBuffer:retained offset:0 atIndex:3];
            auto draw=[&](int first,int count){
                [e drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:18 instanceCount:count baseInstance:first];
            };
            if(view)grassBatches.visit(*view,draw);else draw(0,stemCount);
        }
    }
    enum AA { Off,FXAA,MSAA,SSAA,TAA,Hybrid,Ultra };
    int width,height,rw,rh,aa;
    bool multisample()const{return aa==MSAA||aa==Hybrid||aa==Ultra;}
    bool temporal()const{return aa==TAA||aa==Hybrid;}
    Uniforms previous{};
    int sequence=0;
    id<MTLTexture> msColor=nil,msDepth=nil,finished=nil,history[2]={nil,nil};
    id<MTLRenderPipelineState> aaPS=nil,msSky=nil,msSurface=nil,msMeadow=nil;
    id<MTLTexture> multiTexture(MTLPixelFormat format){
        auto td=[MTLTextureDescriptor texture2DDescriptorWithPixelFormat:format width:rw height:rh mipmapped:NO];
        td.textureType=MTLTextureType2DMultisample;
        td.sampleCount=4;
        td.storageMode=MTLStorageModeMemoryless;
        td.usage=MTLTextureUsageRenderTarget;
        auto t=[device newTextureWithDescriptor:td];
        if(!t)throw std::runtime_error("Could not allocate multisample buffer");
        return t;
    }
    static constexpr MTLPixelFormat pixel=MTLPixelFormatBGRA8Unorm;
    id<MTLRenderPipelineState> pipeline(NSString* vertex,NSString* frag, MTLPixelFormat format=hdr, bool z=true,int samples=1,bool record=false) {
        MTLRenderPipelineDescriptor *d=[MTLRenderPipelineDescriptor new];
        d.vertexFunction=[shaders newFunctionWithName:vertex];
        if(frag)d.fragmentFunction=[shaders newFunctionWithName:frag];
        d.colorAttachments[0].pixelFormat=format;
        if(record)d.colorAttachments[1].pixelFormat=hdr;
        d.rasterSampleCount=samples;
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
    Renderer(int outputWidth,int outputHeight,int mode):width(outputWidth),height(outputHeight),
                rw(width*(mode==SSAA||mode==Ultra?2:1)),rh(height*(mode==SSAA||mode==Ultra?2:1)),aa(mode){
        int w=rw,h=rh;
        if(!device)throw std::runtime_error("No Metal device available. Run from a local Mac user session.");
        queue=[device newCommandQueue];
        NSError *err=nil;
        NSString *shadersPath=[NSBundle.mainBundle pathForResource:@"Shaders" ofType:nil];
        if(!shadersPath)shadersPath=@"Shaders";
        NSString *code=[NSString stringWithContentsOfFile:[shadersPath stringByAppendingPathComponent:@"World.metal"] encoding:NSUTF8StringEncoding error:&err];
        if(!code)throw std::runtime_error(err.localizedDescription.UTF8String);
        for(NSString *part in @[@"Pigment.metal",@"Light.metal",@"Weather.metal",@"Meadow.metal",@"Resolve.metal",@"Ink.metal"]){
            NSString *source=[NSString stringWithContentsOfFile:[shadersPath stringByAppendingPathComponent:part] encoding:NSUTF8StringEncoding error:&err];
            if(!source)throw std::runtime_error(err.localizedDescription.UTF8String);
            NSString *line=[NSString stringWithFormat:@"#include \"%@\"",part];
            code=[code stringByReplacingOccurrencesOfString:line withString:source];
        }
        shaders=[device newLibraryWithSource:code options:nil error:&err];
        if(!shaders)throw std::runtime_error(err.localizedDescription.UTF8String);
        hud.init(device,shaders,width,height);
        meadowPS=pipeline(@"meadow",@"surface");
        meadowLightPS=pipeline(@"meadowLight",nil,MTLPixelFormatInvalid);
        skyPS=pipeline(@"full",@"sky");
        surfacePS=pipeline(@"geometry",@"surface");
        shadowPS=pipeline(@"lightSpace",nil,MTLPixelFormatInvalid);
        localPS=pipeline(@"nearSpace",nil,MTLPixelFormatInvalid);
        compositePS=pipeline(@"full",@"composite",aa==Off?pixel:hdr,false);
        if(multisample()){
            if(![device supportsTextureSampleCount:4])throw std::runtime_error("4x MSAA unavailable");
            msSky=pipeline(@"full",@"sky",hdr,true,4);
            msSurface=pipeline(@"geometry",@"surface",hdr,true,4);
            msMeadow=pipeline(@"meadow",@"surface",hdr,true,4);
            msColor=multiTexture(hdr);
            msDepth=multiTexture(MTLPixelFormatDepth32Float);
        }
        if(aa!=Off){
            finished=texture(w,h,hdr);
            aaPS=pipeline(@"full",temporal()?@"temporalResolve":@"spatialResolve",pixel,false,1,temporal());
            if(temporal())for(int i=0;i<2;i++)history[i]=texture(w,h,hdr);
        }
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
        shadow=texture(2304,2304,MTLPixelFormatDepth32Float);
        fine=texture(2016,2016,MTLPixelFormatDepth32Float);
        localShadow=texture(512,512,MTLPixelFormatDepth32Float);
        reflection=texture(w/2,h/2,hdr);
        mirrorDepth=texture(w/2,h/2,MTLPixelFormatDepth32Float);
    }
    void upload(World& w){
        sequence=0;
        shadowDirty=true;
        fixedDirty=true;
        litter=Geometry{};
        lastStructure=forest.revision=downwood.revision=fragments.revision=pickups.revision=structures.revision=baskets.revision=-1;
        terrain.group(device,w.land);
        lastStone=-1;
        baseGround(w.bed);
        focusGround(w,w.camera(0).p);
        lastBed=lastGrass=-1;
        stemCount=int(w.meadow.stems.size());
        grassBatches.groups.clear();
        order.clear();
        if(stemCount){
            stems=[device newBufferWithLength:stemCount*sizeof(Stem) options:MTLResourceStorageModeShared];
            if(!stems)throw std::runtime_error("Blade allocation failed");
            auto* dst=static_cast<Stem*>(stems.contents);
            for(auto& bin:w.meadow.bins)if(!bin.empty()){
                Bounds bounds;
                int start=int(order.size());
                for(auto root:bin){
                    const auto& s=w.meadow.stems[root.id];
                    dst[order.size()]=s;
                    float drift=root.bound+simd_length(s.shape.zw);
                    bounds.include(s.base.xyz-V3{drift,1.2f,drift});
                    bounds.include(s.base.xyz+V3{drift,s.base.w,drift});
                    order.push_back(root.id);
                }
                grassBatches.groups.push_back({bounds,start,int(bin.size())});
            }
            assert(order.size()==size_t(stemCount));
        }
        sync(w);
    }
    Uniforms uniforms(const World& w,Eye eye,float time)const{
        float f=1.f/tanf(.5f*eye.fov*pi/180.f);
        V3 lx=unit(cross(Y,w.sun)),ly=cross(w.sun,lx);
        return {vec4(eye.p,time),vec4(eye.right(),f*height/width),vec4(eye.top(),f),vec4(eye.forward()),
                vec4(w.sun,float(w.scene)),V4{float(rw),float(rh),0,0},
                vec4(lx/39.f,shadowCenter.x),vec4(ly/39.f,shadowCenter.y),w.lights,vec4(eye.p,float(moving.count>0)),V4{float(look),float(inspect),w.meadow.clock,float(w.study)},V4{float(aa),float(sequence),0,0}};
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
        bool ms=!mirror&&multisample();
        if(ms){
            a.texture=msColor;a.resolveTexture=color;
            a.storeAction=MTLStoreActionMultisampleResolve;
            rp.depthAttachment.texture=msDepth;
            rp.depthAttachment.resolveTexture=depth;
            rp.depthAttachment.storeAction=MTLStoreActionMultisampleResolve;
        }
        auto e=[cmd renderCommandEncoderWithDescriptor:rp];
        e.label=mirror?@"Reflection":@"Opaque";
        [e setVertexBytes:&u length:sizeof(u) atIndex:1];
        [e setFragmentBytes:&u length:sizeof(u) atIndex:1];
        [e setFragmentTexture:shadow atIndex:0];
        [e setFragmentTexture:fine atIndex:6];
        [e setFragmentTexture:localShadow atIndex:4];
        [e setDepthStencilState:less];
        [e setRenderPipelineState:ms?msSurface:surfacePS];
        Frustum view(u.eye.xyz,u.axis.xyz,u.right.xyz*u.right.w,u.top.xyz*u.top.w);
        sceneDraw(e,Pass::Opaque,ms,culling?&view:nullptr);
        [e setRenderPipelineState:ms?msSky:skyPS];
        [e drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:3];
        [e endEncoding];
    }
    id<MTLCommandBuffer> render(const World& w,Eye eye,float time,id<MTLTexture> dst,const Interface* ui=nullptr){
        id<MTLCommandBuffer> cmd=[queue commandBuffer];
        sync(w);
        focusGround(w,eye.p);
        moving.set(device,w.moving);
        auto u=uniforms(w,eye,time);
        if(temporal()){
            if(sequence&&(simd_distance(eye.p,previous.eye.xyz)>1.f||simd_dot(eye.forward(),previous.axis.xyz)<.92f||
                previous.paint.x!=u.paint.x||previous.paint.y!=u.paint.y))sequence=0;
            u.quality.y=float(sequence);
            static constexpr V2 offsets[]={{0.f,-.1666667f},{-.25f,.1666667f},{.25f,-.388889f},{-.375f,-.055556f},
                                      {.125f,.277778f},{-.125f,-.277778f},{.375f,.055556f},{-.4375f,.388889f}};
            if(sequence)u.screen.zw=2.f*offsets[(sequence-1)%8]/u.screen.xy;
            if(!sequence)previous=u;
        }
        if(!simd_equal(w.sun,lastSun)){fixedDirty=shadowDirty=true;lastSun=w.sun;}
        for(int pass=0;pass<2;pass++){
            bool fixed=pass==0;
            if(!(fixed?fixedDirty:shadowDirty))continue;
            auto rp=[MTLRenderPassDescriptor renderPassDescriptor];
            rp.depthAttachment.texture=pass?fine:shadow;
            rp.depthAttachment.loadAction=MTLLoadActionClear;
            rp.depthAttachment.clearDepth=1;
            rp.depthAttachment.storeAction=MTLStoreActionStore;
            auto e=[cmd renderCommandEncoderWithDescriptor:rp];
            e.label=pass?@"Editable sunlight":@"Static sunlight";
            [e setDepthStencilState:less];
            [e setRenderPipelineState:shadowPS];
            auto light=u;
            light.quality.z=pass;
            [e setVertexBytes:&light length:sizeof(light) atIndex:1];
            [e setDepthBias:pass?.000005f:.000024f slopeScale:pass?.83f:1.15f clamp:.0015f];
            sceneDraw(e,pass?Pass::Editable:Pass::Static);
            [e endEncoding];
            if(fixed)fixedDirty=false;else shadowDirty=false;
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
        a.texture=aa==Off?dst:finished;
        a.loadAction=MTLLoadActionDontCare;
        a.storeAction=MTLStoreActionStore;
        auto e=[cmd renderCommandEncoderWithDescriptor:rp];
        e.label=@"Water and finish";
        [e setRenderPipelineState:compositePS];
        [e setFragmentBytes:&u length:sizeof(u) atIndex:1];
        [e setFragmentTexture:shadow atIndex:0];
        [e setFragmentTexture:fine atIndex:6];
        [e setFragmentTexture:localShadow atIndex:4];
        [e setFragmentTexture:color atIndex:1];
        [e setFragmentTexture:depth atIndex:2];
        [e setFragmentTexture:reflection atIndex:3];
        [e setFragmentTexture:glow atIndex:5];
        [e drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:3];
        [e endEncoding];
        if(aa!=Off){
            auto finalPass=[MTLRenderPassDescriptor renderPassDescriptor];
            finalPass.colorAttachments[0].texture=dst;
            finalPass.colorAttachments[0].loadAction=MTLLoadActionDontCare;
            finalPass.colorAttachments[0].storeAction=MTLStoreActionStore;
            int next=sequence%2;
            if(temporal()){
                finalPass.colorAttachments[1].texture=history[next];
                finalPass.colorAttachments[1].loadAction=MTLLoadActionDontCare;
                finalPass.colorAttachments[1].storeAction=MTLStoreActionStore;
            }
            auto resolve=[cmd renderCommandEncoderWithDescriptor:finalPass];
            resolve.label=@"Anti-aliasing";
            [resolve setRenderPipelineState:aaPS];
            [resolve setFragmentBytes:&u length:sizeof(u) atIndex:1];
            [resolve setFragmentTexture:finished atIndex:0];
            if(temporal()){
                [resolve setFragmentBytes:&previous length:sizeof(previous) atIndex:2];
                [resolve setFragmentTexture:depth atIndex:1];
                [resolve setFragmentTexture:history[1-next] atIndex:2];
                previous=u;
                sequence++;
            }
            [resolve drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:3];
            [resolve endEncoding];
        }
        if(ui&&!ui->hidden){
            hud.paint(w,eye,*ui);
            hud.encode(device,cmd,dst);
        }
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
