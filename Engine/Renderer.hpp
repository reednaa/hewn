#pragma once
#import <Cocoa/Cocoa.h>
#import <MetalKit/MetalKit.h>
#include "Display.hpp"
#include "World.hpp"
#include "Visibility.hpp"
#include "Reflection.hpp"
#include "FrameUpload.hpp"
#include "HumanDraw.hpp"
#include "DebrisCulling.hpp"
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
    V4 observer,paint,quality,hydro,basin;
};
struct Geometry {
    id<MTLBuffer> vertices=nil;
    id<MTLCommandBuffer> reader=nil;
    int count=0;
    int revision=0;
    Bounds bounds;
    Batches batches;
    std::vector<std::pair<int,int>> bent;
    Vertex* allocate(id<MTLDevice> device,int n){
        count=n;
        if(!count){vertices=nil;return nullptr;}
        vertices=[device newBufferWithLength:size_t(count)*sizeof(Vertex) options:MTLResourceStorageModeShared];
        if(!vertices)throw std::runtime_error("Geometry allocation failed");
        return static_cast<Vertex*>(vertices.contents);
    }
    void append(id<MTLDevice> device,const Mesh& mesh,int generation,id<MTLCommandBuffer> cmd){
        int next=int(mesh.v.size());
        bool replace=revision!=generation||count>next;
        // All readers are submitted in order on the renderer's one queue.
        bool busy=replace&&reader&&reader.status<MTLCommandBufferStatusCompleted;
        reader=cmd;
        if(!replace&&count==next)return;
        if(!next){count=0;revision=generation;vertices=nil;return;}
        size_t limit=size_t(next)*sizeof(Vertex);
        if(busy||!vertices||vertices.length<limit){
            vertices=[device newBufferWithLength:std::max<size_t>(65536,2*limit) options:MTLResourceStorageModeShared];
            if(!vertices)throw std::runtime_error("Debris allocation failed");
            count=0;
        }
        // A generation reset may reuse an idle allocation. An ordinary
        // append only writes beyond the prefix visible to earlier commands.
        if(replace)count=0;
        auto* dst=static_cast<Vertex*>(vertices.contents);
        size_t jobs=std::min<size_t>(8,1+((next-count)*sizeof(Vertex))/(2*1024*1024));
        Batches::parallel(jobs,[&](size_t i){
            size_t start=count+(next-count)*i/jobs;
            size_t end=count+(next-count)*(i+1)/jobs;
            std::memcpy(dst+start,mesh.v.data()+start,(end-start)*sizeof(Vertex));
        });
        revision=generation;
        count=next;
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
}
#include "ValleyDraw.hpp"
namespace sw {
// A notch changes one tree and shifts every later vertex in the stream.
// Split at fixed span boundaries, not vertex offsets. Unchanged stretches
// keep their GPU storage, bounds and draw order even when the prefix shrinks.
struct TreeBuffers {
    static constexpr int spansPerBlock=12;
    std::vector<Geometry> blocks;
    int firstSpan=0,count=0,revision=0;

    void sync(id<MTLDevice> device,const Forest& forest,bool rooted){
        firstSpan=rooted?0:forest.rootSpans;
        int end=rooted?forest.rootSpans:int(forest.spans.size());
        blocks.resize((end-firstSpan+spansPerBlock-1)/spansPerBlock);
        count=0;
        int first=firstSpan;
        for(auto& block:blocks){
            int last=std::min(first+spansPerBlock,end);
            int start=forest.spans[first].first;
            int n=forest.spans[last-1].end-start;
            count+=n;
            auto& ranges=block.batches.groups;
            auto* src=n?forest.standing.v.data()+start:nullptr;
            bool same=block.count==n&&int(ranges.size())==last-first;
            for(int i=first;same&&i<last;i++){
                auto& span=forest.spans[i];
                same=ranges[i-first].count==span.end-span.first;
            }
            // Compare even equal-length blocks. A crack can move vertices
            // without changing the number of triangles.
            if(!same||(n&&std::memcmp(src,block.vertices.contents,n*sizeof(Vertex)))){
                auto* dst=block.allocate(device,n);
                if(n)std::memcpy(dst,src,n*sizeof(Vertex));
                ranges.clear();
                for(int i=first;i<last;i++){
                    auto& span=forest.spans[i];
                    Bounds box;
                    for(int k=span.first;k<span.end;k++)box.include(forest.standing.v[k]);
                    ranges.push_back({box,span.first-start,span.end-span.first});
                }
            }
            first=last;
        }
    }
    void pose(const Forest& forest){
        int span=firstSpan;
        for(auto& block:blocks){
            block.bent.clear();
            for(auto& range:block.batches.groups)
                if(forest.stirring(forest.spans[span++]))
                    block.bent.emplace_back(range.start,range.start+range.count);
        }
    }
    void draw(id<MTLRenderCommandEncoder> e,const Frustum* view,bool dynamic)const{
        for(auto& block:blocks)block.draw(e,view,dynamic);
    }
};
struct Renderer {
    HumanDraw humans;
    ValleyDraw valleyDraw;
    id<MTLRenderPipelineState> channelPS=nil;
    id<MTLBuffer> heights=nil,wetCells=nil;
    int levelRevision=-1,wetCount=0;
    ReflectionWindow::Camera riverCamera{};
    V2 riverOffset{};
    float riverLevel=0;
    std::vector<Bounds> riverTiles;
    void boundRiver(const WaterSystem& surface,const std::vector<int>& wet){
        // Every corner in waterLevel() averages up to four wet neighbours.
        // The vertical range of a tile and its eight neighbours encloses
        // every projected triangle, also when a bank has just changed.
        constexpr int tile=8,n=WaterSystem::n,side=n/tile;
        static_assert(side*tile==n);
        std::array<V2,side*side> levels;
        levels.fill({INFINITY,INFINITY});
        for(int id:wet){
            auto& range=levels[(id/n/tile)*side+id%n/tile];
            auto h=surface.surface[id];
            float y=h.y>.001f?h.x:0.f;
            range=simd_min(range,V2{y,-y});
        }
        riverTiles.clear();
        for(int j=0;j<side;j++)for(int i=0;i<side;i++){
            auto h=levels[j*side+i];
            if(!std::isfinite(h.x))continue;
            for(int y=std::max(j-1,0);y<=std::min(j+1,side-1);y++)
                for(int x=std::max(i-1,0);x<=std::min(i+1,side-1);x++)
                    h=simd_min(h,levels[y*side+x]);
            V2 lo=(V2{float(i),float(j)}-side*.5f)*(tile*WaterSystem::pitch);
            V2 hi=lo+tile*WaterSystem::pitch;
            riverTiles.push_back({up(lo,h.x)-.01f,up(hi,-h.y)+.01f});
        }
    }
    void reflectRiver(const Uniforms& u){
        // Bound the projected rectangle by dividing both extrema by the
        // nearest and farthest depths of each tile. Clamp at 4 cm, just
        // before the 4.5 cm Metal near plane, to include clipped triangles.
        V3 x=u.right.xyz*u.right.w,y=-u.top.xyz*u.top.w,z=u.axis.xyz;
        V2 lo{1,1},hi{-1,-1};
        for(auto& box:riverTiles){
            V3 d=(box.lo+box.hi)*.5f-u.eye.xyz,r=(box.hi-box.lo)*.5f;
            float depth=simd_dot(z,d),dz=simd_dot(simd_abs(z),r);
            if(depth+dz<.04f)continue;
            float nearZ=std::max(.04f,depth-dz),farZ=depth+dz;
            V2 center{simd_dot(x,d),simd_dot(y,d)};
            V2 radius{simd_dot(simd_abs(x),r),simd_dot(simd_abs(y),r)};
            V2 a=simd_min((center-radius)/nearZ,(center-radius)/farZ);
            V2 b=simd_max((center+radius)/nearZ,(center+radius)/farZ);
            if(simd_any(a>1.001f)||simd_any(b< -1.001f))continue;
            lo=simd_min(lo,a);hi=simd_max(hi,b);
        }
        water.ready=true;
        if(simd_any(lo>hi)){water.rect={};return;}
        V2 size=u.screen.xy;
        V2 a=simd_max(V2{},(lo+1.f)*.5f*size-2.f),b=simd_min(size,(hi+1.f)*.5f*size+2.f);
        water.constrain(size,{unsigned(a.x),unsigned(a.y),unsigned(b.x),unsigned(b.y)});
    }
    void drawWater(id<MTLCommandBuffer> cmd,Uniforms& u,const World& w){
        if(!w.terrain)return;
        auto& water=w.water;
        u.hydro={1,riverLevel,WaterSystem::n,WaterSystem::pitch};
        u.basin={shadowHeight,w.terrain->warmth,w.terrain->rain,float(w.terrain->region)};
        // The depth-only channel pass depends on projection and water data.
        // It has no time or lighting inputs. Reuse its stored depth until
        // either changes, while shading waves and reflections every frame.
        ReflectionWindow::Camera camera{u.eye.xyz,u.right,u.top,u.axis,w.bed.revision};
        if(levelRevision==water.revision&&camera==riverCamera&&simd_equal(u.screen.zw,riverOffset))return;
        riverCamera=camera;riverOffset=u.screen.zw;
        auto level=water.height(u.eye.xz);
        if(level< -900){
            float nearest=INFINITY;
            V2 target=u.eye.xz+u.axis.xz*6.f;
            for(int i:water.route){
                if(water.cells[i].depth<.01)continue;
                float d=simd_distance_squared(WaterSystem::position(i),target);
                if(d<nearest){nearest=d;level=water.head(i);}
            }
        }
        u.hydro.y=riverLevel=level< -900?0:level;
        if(levelRevision!=water.revision){
            levelRevision=water.revision;
            std::vector<int> wet;wet.reserve(water.route.size());
            for(auto i:water.route)if(water.cells[i].depth>.001f)wet.push_back(i);
            wetCount=int(wet.size());
            boundRiver(water,wet);
            if(wetCount){
                heights=[device newBufferWithBytes:water.surface.data() length:water.surface.size()*sizeof(V2) options:MTLResourceStorageModeShared];
                wetCells=[device newBufferWithBytes:wet.data() length:wet.size()*sizeof(int) options:MTLResourceStorageModeShared];
                if(!heights||!wetCells)throw std::runtime_error("Water allocation failed");
            }
        }
        auto rp=[MTLRenderPassDescriptor renderPassDescriptor];
        rp.depthAttachment.texture=frame.river;
        rp.depthAttachment.loadAction=MTLLoadActionClear;
        rp.depthAttachment.clearDepth=1;
        rp.depthAttachment.storeAction=MTLStoreActionStore;
        auto e=[cmd renderCommandEncoderWithDescriptor:rp];
        e.label=@"Water surface";
        if(wetCount){
            [e setDepthStencilState:less];[e setRenderPipelineState:channelPS];
            [e setVertexBytes:&u length:sizeof(u) atIndex:1];
            [e setVertexBuffer:heights offset:0 atIndex:0];
            [e setVertexBuffer:wetCells offset:0 atIndex:2];
            [e drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:6 instanceCount:wetCount];
        }
        [e endEncoding];
    }
    HUD hud;
    id<MTLDevice> device=MTLCreateSystemDefaultDevice();
    id<MTLCommandQueue> queue=nil;
    id<MTLLibrary> shaders=nil;
    id<MTLRenderPipelineState> skyPS=nil,surfacePS=nil,shadowPS=nil,localPS=nil;
    id<MTLRenderPipelineState> compositePS=nil,directPS=nil,spatialPS=nil,temporalPS=nil;
    id<MTLTexture> shadow=nil,localShadow=nil;
    bool shadowDirty=true,fixedDirty=true,culling=true;
    id<MTLTexture> fine=nil;
    V3 lastSun{};
    static constexpr MTLPixelFormat hdr=MTLPixelFormatRGBA16Float;
    id<MTLDepthStencilState> less=nil;
    Geometry terrain,objects,anchored,moving,litter,fragments,pickups,structures,baskets;
    TreeBuffers forest,downwood;
    int lastStructure=-1,lastStone=-1;
    void syncMineral(const World& w){
        if(lastStone==w.stoneDamage.revision)return;
        // Each triangle has one material and one anchor ID.
        Batches::group(w.props,objects.batches,&anchored.batches,[&](const Vertex& v){
            uint32_t anchor=v.attrs>>16;
            if(!anchor)return 0;
            return w.meadow.flowers.stem(anchor)>=0?-1:1;
        },[&](int kind,int count){return (kind?anchored:objects).allocate(device,count);});
        lastStone=w.stoneDamage.revision;
        fixedDirty=shadowDirty=true;
    }
    Batches grassBatches;
    id<MTLBuffer> bladeIndices=nil;
    FrameUploads uploads;
    DebrisCulling debris,active;
    std::vector<int> stemSlot;
    id<MTLComputePipelineState> brightPS=nil,waterPS=nil;
    id<MTLRenderPipelineState> terrainDepth=nil,msTerrainDepth=nil;
    ReflectionWindow water;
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
    float shadowHeight=1;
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
        float height=w.terrain?roundf(eye.y/4)*4.f:1.f;
        if(!simd_equal(shadowCenter,focus)||height!=shadowHeight){
            shadowCenter=focus;shadowHeight=height;shadowDirty=true;
            if(w.terrain)fixedDirty=true;
        }
        if(w.terrain){valleyDraw.focus(device,w.bed,eye.xz);return;}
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
        if(!valleyDraw.pages.empty()){valleyDraw.draw(e,view);return;}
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
    void sync(const World& w,FrameUpload& upload){
        syncMineral(w);
        litter.append(device,w.litter.mesh,w.litter.revision,upload.submitted);
        auto refresh=[&](Geometry& g,const Mesh& mesh,int revision){
            if(g.revision!=revision){
                if(w.terrain && &g==&pickups)
                    Batches::group(mesh,g.batches,nullptr,[](const Vertex&){return 0;},
                                   [&](int,int count){return g.allocate(device,count);});
                else {g.batches.groups.clear();g.set(device,mesh);}
                g.revision=revision;
                fixedDirty=true;
            }
        };
        if(forest.revision!=w.forest.rootRevision){
            forest.sync(device,w.forest,true);
            forest.revision=w.forest.rootRevision;
            fixedDirty=true;
        }
        if(downwood.revision!=w.forest.revision){
            downwood.sync(device,w.forest,false);
            downwood.revision=w.forest.revision;
            fixedDirty=true;
        }
        // Suppress the still copy of a touched crown while its actual
        // bent vertices are submitted through the dynamic geometry pass.
        forest.pose(w.forest);
        downwood.pose(w.forest);
        fragments.append(device,w.forest.debris.landed,w.forest.debris.generation,upload.submitted);
        refresh(pickups,w.survival.mesh,w.survival.revision);
        refresh(baskets,w.storage.mesh,w.storage.revision);
        refresh(structures,w.housing.solids,w.housing.revision);
        upload.meadow(device,w.meadow,stemSlot);
        upload.ground(device,w);
        retained=upload.poses;
        supports=upload.supports;
        anchors=upload.anchors?upload.anchors:supports;
        if(lastGrass!=w.meadow.revision||lastBed!=w.bed.revision||lastStructure!=w.structureRevision){
            lastGrass=w.meadow.revision;
            lastStructure=w.structureRevision;
            lastBed=w.bed.revision;
            shadowDirty=true;
        }
    }
    enum class Pass { Static, Editable, Opaque };
    void sceneDraw(id<MTLRenderCommandEncoder> e,Pass pass,bool ms=false,const Frustum* view=nullptr,bool mirror=false)const{
        [e setVertexBuffer:supports offset:0 atIndex:2];
        if(pass!=Pass::Editable){
            terrain.draw(e,view);
            objects.draw(e,view);
            forest.draw(e,view,pass==Pass::Opaque);
            downwood.draw(e,view,pass==Pass::Opaque);
            pickups.draw(e,view);
            structures.draw(e);
            baskets.draw(e);
        }
        if(pass==Pass::Static)return;
        drawGround(e,view);
        [e setVertexBuffer:anchors offset:0 atIndex:2];
        // Anchored objects move with excavations and can leave their
        // original bounds. Keep the entire set for the editable sun map.
        anchored.draw(e,pass==Pass::Editable?nullptr:view);
        [e setVertexBuffer:supports offset:0 atIndex:2];
        if(pass==Pass::Opaque){
            litter.draw(e);
            if(debris.groups)debris.draw(e,fragments.vertices,mirror);
            else fragments.draw(e);
            if(active.groups)active.draw(e,moving.vertices,mirror);
            else moving.draw(e);
        }
        if(stemCount){
            [e setRenderPipelineState:pass==Pass::Editable?meadowLightPS:(ms?msMeadow:meadowPS)];
            [e setVertexBuffer:stems offset:0 atIndex:0];
            [e setVertexBuffer:retained offset:0 atIndex:3];
            auto draw=[&](int first,int count){
                // Inspection needs independent barycentric coordinates per triangle.
                if(inspect==1)[e drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:18 instanceCount:count baseInstance:first];
                else [e drawIndexedPrimitives:MTLPrimitiveTypeTriangle indexCount:18 indexType:MTLIndexTypeUInt16
                              indexBuffer:bladeIndices indexBufferOffset:0 instanceCount:count baseVertex:0 baseInstance:first];
            };
            if(!valleyDraw.pages.empty()){
                int start=0,n=0;
                for(auto& span:grassBatches.groups){
                    auto mid=(span.bounds.lo.xz+span.bounds.hi.xz)*.5f;
                    if(simd_distance_squared(mid,valleyDraw.eye)>sq(32.f)||(view&&!view->sees(span.bounds))){
                        if(n)draw(start,n);n=0;continue;
                    }
                    if(!n)start=span.start;
                    n+=span.count;
                }
                if(n)draw(start,n);
            }else if(view)grassBatches.visit(*view,draw);else draw(0,stemCount);
        }
    }
    enum AA { Off,FXAA,MSAA,SSAA,TAA,Hybrid,Ultra };
    struct Targets {
        FrameSize size;
        int aa=Off;
        id<MTLTexture> reflection=nil,river=nil,mirrorDepth=nil,color=nil,depth=nil,glow=nil;
        id<MTLTexture> msColor=nil,msDepth=nil,finished=nil,history[2]={nil,nil};
        bool multisample()const{return aa==MSAA||aa==Hybrid||aa==Ultra;}
        bool temporal()const{return aa==TAA||aa==Hybrid;}
        bool direct()const{return size.native()&&(aa==Off||aa==MSAA);}
    } frame;
    bool temporal()const{return frame.temporal();}
    Uniforms previous{};
    int sequence=0;
    id<MTLRenderPipelineState> msSky=nil,msSurface=nil,msMeadow=nil;
    id<MTLTexture> transient(int w,int h,MTLPixelFormat format,bool ms){
        auto td=[MTLTextureDescriptor texture2DDescriptorWithPixelFormat:format width:w height:h mipmapped:NO];
        if(ms){td.textureType=MTLTextureType2DMultisample;td.sampleCount=4;}
        td.storageMode=MTLStorageModeMemoryless;
        td.usage=MTLTextureUsageRenderTarget;
        auto t=[device newTextureWithDescriptor:td];
        if(!t)throw std::runtime_error("Could not allocate transient render target");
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
    Renderer(){
        if(!device)throw std::runtime_error("No Metal device available. Run from a local Mac user session.");
        queue=[device newCommandQueue];
        NSError *err=nil;
        NSString *shadersPath=[NSBundle.mainBundle pathForResource:@"Shaders" ofType:nil];
        if(!shadersPath)shadersPath=@"Shaders";
        NSString *code=[NSString stringWithContentsOfFile:[shadersPath stringByAppendingPathComponent:@"World.metal"] encoding:NSUTF8StringEncoding error:&err];
        if(!code)throw std::runtime_error(err.localizedDescription.UTF8String);
        for(NSString *part in @[@"Pigment.metal",@"Light.metal",@"Weather.metal",@"Meadow.metal",@"Debris.metal",@"Resolve.metal",@"Ink.metal",@"Human.metal"]){
            NSString *source=[NSString stringWithContentsOfFile:[shadersPath stringByAppendingPathComponent:part] encoding:NSUTF8StringEncoding error:&err];
            if(!source)throw std::runtime_error(err.localizedDescription.UTF8String);
            NSString *line=[NSString stringWithFormat:@"#include \"%@\"",part];
            code=[code stringByReplacingOccurrencesOfString:line withString:source];
        }
        shaders=[device newLibraryWithSource:code options:nil error:&err];
        if(!shaders)throw std::runtime_error(err.localizedDescription.UTF8String);
        hud.init(device,shaders);
        meadowPS=pipeline(@"meadow",@"surface");
        meadowLightPS=pipeline(@"meadowLight",nil,MTLPixelFormatInvalid);
        debris.init(device,shaders);
        active=debris;
        // A pair of triangles shares two endpoints. Keep each of the three
        // spans separate so wind and clipped tips retain their exact values.
        static constexpr uint16_t indices[]={0,1,2,2,1,5,6,7,8,8,7,11,12,13,14,14,13,17};
        bladeIndices=[device newBufferWithBytes:indices length:sizeof(indices) options:MTLResourceStorageModeShared];
        if(!bladeIndices)throw std::runtime_error("Meadow index allocation failed");
        skyPS=pipeline(@"full",@"sky");
        surfacePS=pipeline(@"geometry",@"surface");
        humans.surface=pipeline(@"humanBounds",@"humanPixel");
        humans.depth=pipeline(@"humanShadow",nil,MTLPixelFormatInvalid);
        channelPS=pipeline(@"waterLevel",nil,MTLPixelFormatInvalid);
        shadowPS=pipeline(@"lightSpace",nil,MTLPixelFormatInvalid);
        localPS=pipeline(@"nearSpace",nil,MTLPixelFormatInvalid);
        directPS=pipeline(@"full",@"composite",pixel,false);
        brightPS=[device newComputePipelineStateWithFunction:[shaders newFunctionWithName:@"extractLight"] error:&err];
        if(!brightPS)throw std::runtime_error(err.localizedDescription.UTF8String);
        waterPS=[device newComputePipelineStateWithFunction:[shaders newFunctionWithName:@"findWater"] error:nil];
        if(waterPS)terrainDepth=pipeline(@"geometry",nil,MTLPixelFormatInvalid);
        auto ds=[MTLDepthStencilDescriptor new];
        ds.depthCompareFunction=MTLCompareFunctionLessEqual;
        ds.depthWriteEnabled=YES;
        less=[device newDepthStencilStateWithDescriptor:ds];
        shadow=texture(2304,2304,MTLPixelFormatDepth32Float);
        fine=texture(2016,2016,MTLPixelFormatDepth32Float);
        localShadow=texture(512,512,MTLPixelFormatDepth32Float);
    }
    // Resizing, changing displays and switching AA only replace the
    // resolution-dependent targets. In-flight frames retain their resources.
    void configure(int outputWidth,int outputHeight,int mode,DisplaySettings settings){
        auto size=FrameSize::forDisplay(outputWidth,outputHeight,settings.renderScale,mode==SSAA||mode==Ultra);
        Viewport viewport(V2{float(outputWidth),float(outputHeight)},settings.zoom);
        if(size==frame.size&&frame.aa==mode){
            hud.resize(viewport);
            return;
        }
        int w=size.worldWidth,h=size.worldHeight;
        if(w>16384||h>16384||int64_t(w)*h>8192LL*8192)
            throw std::runtime_error("Requested render size is too large");
        Targets next;
        next.aa=mode;
        next.size=size;
        if(next.multisample()){
            if(![device supportsTextureSampleCount:4])throw std::runtime_error("4x MSAA unavailable");
            if(waterPS&&!msTerrainDepth)msTerrainDepth=pipeline(@"geometry",nil,MTLPixelFormatInvalid,true,4);
            if(!msSky)msSky=pipeline(@"full",@"sky",hdr,true,4);
            if(!humans.msSurface)humans.msSurface=pipeline(@"humanBounds",@"humanPixel",hdr,true,4);
            if(!msSurface)msSurface=pipeline(@"geometry",@"surface",hdr,true,4);
            if(!msMeadow)msMeadow=pipeline(@"meadow",@"surface",hdr,true,4);
            next.msColor=transient(w,h,hdr,true);
            next.msDepth=transient(w,h,MTLPixelFormatDepth32Float,true);
        }
        if(!next.direct()){
            if(!compositePS)compositePS=pipeline(@"full",@"composite",hdr,false);
            next.finished=texture(w,h,hdr);
            if(next.temporal()){
                if(!temporalPS)temporalPS=pipeline(@"full",@"temporalResolve",pixel,false,1,true);
                for(auto& h:next.history)h=texture(outputWidth,outputHeight,hdr);
            }else if(!spatialPS)spatialPS=pipeline(@"full",@"spatialResolve",pixel,false);
        }
        auto bloom=[MTLTextureDescriptor texture2DDescriptorWithPixelFormat:hdr width:w/4 height:h/4 mipmapped:YES];
        bloom.storageMode=MTLStorageModePrivate;
        bloom.usage=MTLTextureUsageShaderRead|MTLTextureUsageShaderWrite;
        next.glow=[device newTextureWithDescriptor:bloom];
        if(!next.glow)throw std::runtime_error("Could not allocate highlight texture");
        next.depth=texture(w,h,MTLPixelFormatDepth32Float);
        next.river=texture(w,h,MTLPixelFormatDepth32Float);
        next.color=texture(w,h,hdr);
        next.reflection=texture(w/2,h/2,hdr);
        next.mirrorDepth=transient(w/2,h/2,MTLPixelFormatDepth32Float,false);
        frame=std::move(next);
        levelRevision=-1;
        water={};
        hud.resize(viewport);
        sequence=0;
        previous={};
    }
    void upload(World& w){
        levelRevision=-1;heights=nil;wetCells=nil;wetCount=0;
        hud.aim={};
        sequence=0;
        shadowDirty=true;
        fixedDirty=true;
        litter=Geometry{};
        lastStructure=forest.revision=downwood.revision=fragments.revision=pickups.revision=structures.revision=baskets.revision=-1;
        Batches::group(w.land,terrain.batches,nullptr,[](const Vertex&){return 0;},
                       [&](int,int count){return terrain.allocate(device,count);});
        lastStone=-1;
        valleyDraw.reset(device,w);
        if(!w.terrain)baseGround(w.bed);
        focusGround(w,w.camera(0).p);
        lastBed=lastGrass=-1;
        stemCount=int(w.meadow.stems.size());
        grassBatches.groups.clear();
        uploads={};water={};
        debris.reset();active.reset();
        stemSlot.resize(stemCount);
        if(stemCount){
            stems=[device newBufferWithLength:stemCount*sizeof(Stem) options:MTLResourceStorageModeShared];
            if(!stems)throw std::runtime_error("Blade allocation failed");
            auto* dst=static_cast<Stem*>(stems.contents);
            int cursor=0;
            for(auto& bin:w.meadow.bins)if(!bin.empty()){
                Bounds bounds;
                int start=cursor;
                for(auto root:bin){
                    const auto& s=w.meadow.stems[root.id];
                    dst[cursor]=s;
                    float drift=root.bound+simd_length(s.shape.zw);
                    bounds.include(s.base.xyz-V3{drift,1.2f,drift});
                    bounds.include(s.base.xyz+V3{drift,s.base.w,drift});
                    stemSlot[root.id]=cursor++;
                }
                grassBatches.groups.push_back({bounds,start,int(bin.size())});
            }
            assert(cursor==stemCount);
        }
        sync(w,uploads.acquire(nil));
    }
    Uniforms uniforms(const World& w,Eye eye,float time)const{
        const auto& [width,height,rw,rh]=frame.size;
        float f=1.f/tanf(.5f*eye.fov*pi/180.f);
        V3 lx=unit(cross(Y,w.sun)),ly=cross(w.sun,lx);
        return {vec4(eye.p,time),vec4(eye.right(),f*height/width),vec4(eye.top(),f),vec4(eye.forward()),
                vec4(w.sun,float(w.scene)),V4{float(rw),float(rh),0,0},
                vec4(lx/39.f,shadowCenter.x),vec4(ly/39.f,shadowCenter.y),w.lights,vec4(eye.p,float(moving.count>0)),V4{float(look),float(inspect),w.meadow.clock,float(w.study)},V4{float(frame.aa),float(sequence),0,0}};
    }
    void findWater(id<MTLCommandBuffer> cmd,const Uniforms& u){
        // The opaque pass will fully replace depth later in the command.
        // Use the same projection and MSAA sample positions as that pass.
        bool ms=frame.multisample();
        auto rp=[MTLRenderPassDescriptor renderPassDescriptor];
        rp.depthAttachment.texture=ms?frame.msDepth:frame.depth;
        rp.depthAttachment.loadAction=MTLLoadActionClear;
        rp.depthAttachment.clearDepth=1;
        rp.depthAttachment.storeAction=ms?MTLStoreActionMultisampleResolve:MTLStoreActionStore;
        if(ms)rp.depthAttachment.resolveTexture=frame.depth;
        auto e=[cmd renderCommandEncoderWithDescriptor:rp];
        e.label=@"Water occluders";
        [e setVertexBytes:&u length:sizeof(u) atIndex:1];
        [e setVertexBuffer:supports offset:0 atIndex:2];
        [e setDepthStencilState:less];
        [e setRenderPipelineState:ms?msTerrainDepth:terrainDepth];
        Frustum camera(u.eye.xyz,u.axis.xyz,u.right.xyz*u.right.w,u.top.xyz*u.top.w);
        terrain.draw(e,&camera);
        drawGround(e,&camera);
        [e endEncoding];
        auto scan=[cmd computeCommandEncoder];
        scan.label=@"Water bounds";
        [scan setComputePipelineState:waterPS];
        [scan setTexture:frame.depth atIndex:0];
        [scan setBuffer:water.range offset:0 atIndex:0];
        [scan setBytes:&u length:sizeof(u) atIndex:1];
        [scan dispatchThreads:MTLSizeMake(frame.depth.width,frame.depth.height,1)
                 threadsPerThreadgroup:MTLSizeMake(32,8,1)];
        [scan endEncoding];
    }
    void drawScene(id<MTLCommandBuffer> cmd,Uniforms u,bool mirror){
        if(mirror){
            u.eye.y=2*u.hydro.y-u.eye.y; u.top.y*=-1; u.axis.y*=-1;
            u.axis.w=1;
        }
        auto rp=[MTLRenderPassDescriptor renderPassDescriptor];
        auto a=rp.colorAttachments[0];
        a.texture=mirror?frame.reflection:frame.color;
        a.loadAction=MTLLoadActionDontCare;
        a.storeAction=MTLStoreActionStore;
        rp.depthAttachment.texture=mirror?frame.mirrorDepth:frame.depth;
        rp.depthAttachment.loadAction=MTLLoadActionClear;
        rp.depthAttachment.clearDepth=1;
        rp.depthAttachment.storeAction=mirror?MTLStoreActionDontCare:MTLStoreActionStore;
        bool ms=!mirror&&frame.multisample();
        if(ms){
            a.texture=frame.msColor;a.resolveTexture=frame.color;
            a.storeAction=MTLStoreActionMultisampleResolve;
            rp.depthAttachment.texture=frame.msDepth;
            rp.depthAttachment.resolveTexture=frame.depth;
            rp.depthAttachment.storeAction=MTLStoreActionMultisampleResolve;
        }
        auto e=[cmd renderCommandEncoderWithDescriptor:rp];
        e.label=mirror?@"Reflection":@"Opaque";
        if(mirror&&water.ready)[e setScissorRect:water.rect];
        [e setVertexBytes:&u length:sizeof(u) atIndex:1];
        [e setFragmentBytes:&u length:sizeof(u) atIndex:1];
        [e setFragmentTexture:shadow atIndex:0];
        [e setFragmentTexture:fine atIndex:6];
        [e setFragmentTexture:localShadow atIndex:4];
        [e setDepthStencilState:less];
        [e setRenderPipelineState:ms?msSurface:surfacePS];
        V3 right=u.right.xyz*u.right.w,top=u.top.xyz*u.top.w;
        auto view=mirror?water.view(u.eye.xyz,u.axis.xyz,right,top):Frustum(u.eye.xyz,u.axis.xyz,right,top);
        sceneDraw(e,Pass::Opaque,ms,culling?&view:nullptr,mirror);
        humans.draw(e,ms);
        [e setRenderPipelineState:ms?msSky:skyPS];
        [e drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:3];
        [e endEncoding];
    }
    id<MTLCommandBuffer> render(const World& w,Eye eye,float time,id<MTLTexture> dst,const Interface* ui=nullptr){
        assert(dst.width==NSUInteger(frame.size.width)&&dst.height==NSUInteger(frame.size.height));
        id<MTLCommandBuffer> cmd=[queue commandBuffer];
        auto& upload=uploads.acquire(cmd);
        sync(w,upload);
        Eye player=eye;
        if(w.body.active&&w.body.inspect)eye=w.body.camera();
        focusGround(w,eye.p);
        upload.geometry(device,w.moving);
        moving.vertices=upload.moving;
        moving.count=int(w.moving.v.size());
        auto u=uniforms(w,eye,time);
        Frustum personView(eye.p,u.axis.xyz,u.right.xyz*u.right.w,u.top.xyz*u.top.w);
        humans.prepare(device,w,upload,culling?&personView:nullptr);
        if(humans.count)u.observer.w=1;
        if(temporal()){
            if(sequence&&(simd_distance(eye.p,previous.eye.xyz)>1.f||simd_dot(eye.forward(),previous.axis.xyz)<.92f||
                previous.paint.x!=u.paint.x||previous.paint.y!=u.paint.y))sequence=0;
            u.quality.y=float(sequence);
            static constexpr V2 offsets[]={{0.f,-.1666667f},{-.25f,.1666667f},{.25f,-.388889f},{-.375f,-.055556f},
                                      {.125f,.277778f},{-.125f,-.277778f},{.375f,.055556f},{-.4375f,.388889f}};
            if(sequence)u.screen.zw=2.f*offsets[(sequence-1)%8]/u.screen.xy;
            if(!sequence)previous=u;
        }
        drawWater(cmd,u,w);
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
            auto sunlight=Frustum::sunlight(up(shadowCenter,shadowHeight),u.lightX.xyz*(39.f/12.f),u.lightY.xyz*(39.f/12.f));
            sceneDraw(e,pass?Pass::Editable:Pass::Static,false,pass&&culling?&sunlight:nullptr);
            [e endEncoding];
            if(fixed)fixedDirty=false;else shadowDirty=false;
        }
        if(!culling||inspect||temporal()||!waterPS)water={};
        else if(w.terrain)reflectRiver(u);
        else if(water.request(cmd,u,w.bed.revision))findWater(cmd,u);
        debris.groups=active.groups=0;
        if(culling&&std::max(fragments.count,moving.count)>=int(4*DebrisCulling::span)){
            V3 right=u.right.xyz*u.right.w,top=u.top.xyz*u.top.w;
            V3 flip={1,-1,1};
            Frustum camera(u.eye.xyz,u.axis.xyz,right,top);
            auto mirror=water.view(u.eye.xyz*flip+Y*(2*u.hydro.y),u.axis.xyz*flip,right,top*flip);
            auto near=Frustum::sunlight(u.observer.xyz,u.lightX.xyz*11.f,u.lightY.xyz*11.f);
            debris.prepare(cmd,fragments.vertices,fragments.count,fragments.revision,camera,mirror);
            active.prepare(cmd,moving.vertices,moving.count,0,camera,mirror,&near);
        }
        if(moving.count||humans.count){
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
            if(active.groups)active.draw(e,moving.vertices,2);
            else moving.draw(e);
            humans.draw(e,false,true);
            [e endEncoding];
        }
        if(!inspect&&water.visible()&&(!w.terrain||wetCount))drawScene(cmd,u,true);
        drawScene(cmd,u,false);
        if(look>=2&&!inspect){
            auto compute=[cmd computeCommandEncoder];
            compute.label=@"Highlights";
            [compute setComputePipelineState:brightPS];
            [compute setTexture:frame.color atIndex:0];
            [compute setTexture:frame.glow atIndex:1];
            [compute dispatchThreads:MTLSizeMake(frame.glow.width,frame.glow.height,1) threadsPerThreadgroup:MTLSizeMake(8,8,1)];
            [compute endEncoding];
            auto blit=[cmd blitCommandEncoder];
            [blit generateMipmapsForTexture:frame.glow];
            [blit endEncoding];
        }
        // Keep the final pixels on the tile while blending the interface.
        // Prepare inspection tiles before opening the destination encoder.
        bool impaired=w.body.active&&!w.body.inspect&&w.body.vision()<1;
        const bool overlay=ui&&(!ui->hidden||impaired);
        if(overlay)hud.paint(w,player,*ui);
        id<MTLTexture> cards=overlay&&!temporal()?hud.prepare(device,cmd):nil;
        auto rp=[MTLRenderPassDescriptor renderPassDescriptor];
        auto a=rp.colorAttachments[0];
        a.texture=frame.direct()?dst:frame.finished;
        a.loadAction=MTLLoadActionDontCare;
        a.storeAction=MTLStoreActionStore;
        auto e=[cmd renderCommandEncoderWithDescriptor:rp];
        e.label=@"Water and finish";
        [e setRenderPipelineState:frame.direct()?directPS:compositePS];
        [e setFragmentBytes:&u length:sizeof(u) atIndex:1];
        [e setFragmentTexture:shadow atIndex:0];
        [e setFragmentTexture:fine atIndex:6];
        [e setFragmentTexture:localShadow atIndex:4];
        [e setFragmentTexture:frame.color atIndex:1];
        [e setFragmentTexture:frame.depth atIndex:2];
        [e setFragmentTexture:w.terrain?frame.river:frame.depth atIndex:7];
        [e setFragmentTexture:frame.reflection atIndex:3];
        [e setFragmentTexture:frame.glow atIndex:5];
        [e drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:3];
        if(cards&&frame.direct())hud.draw(e,cards);
        [e endEncoding];
        if(!frame.direct()){
            auto finalPass=[MTLRenderPassDescriptor renderPassDescriptor];
            finalPass.colorAttachments[0].texture=dst;
            finalPass.colorAttachments[0].loadAction=MTLLoadActionDontCare;
            finalPass.colorAttachments[0].storeAction=MTLStoreActionStore;
            int next=sequence%2;
            if(temporal()){
                finalPass.colorAttachments[1].texture=frame.history[next];
                finalPass.colorAttachments[1].loadAction=MTLLoadActionDontCare;
                finalPass.colorAttachments[1].storeAction=MTLStoreActionStore;
            }
            auto resolve=[cmd renderCommandEncoderWithDescriptor:finalPass];
            resolve.label=@"Anti-aliasing";
            [resolve setRenderPipelineState:temporal()?temporalPS:spatialPS];
            [resolve setFragmentBytes:&u length:sizeof(u) atIndex:1];
            [resolve setFragmentTexture:frame.finished atIndex:0];
            if(temporal()){
                [resolve setFragmentBytes:&previous length:sizeof(previous) atIndex:2];
                [resolve setFragmentTexture:frame.depth atIndex:1];
                [resolve setFragmentTexture:w.terrain?frame.river:frame.depth atIndex:3];
                [resolve setFragmentTexture:frame.history[1-next] atIndex:2];
                previous=u;
                sequence++;
            }
            [resolve drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:3];
            if(cards)hud.draw(resolve,cards);
            [resolve endEncoding];
        }
        if(overlay&&temporal())hud.encode(device,cmd,dst);
        return cmd;
    }
    std::vector<unsigned char> read(id<MTLTexture> t)const{
        int width=int(t.width),height=int(t.height);
        std::vector<unsigned char> bytes(size_t(width)*height*4);
        [t getBytes:bytes.data() bytesPerRow:width*4 fromRegion:MTLRegionMake2D(0,0,width,height) mipmapLevel:0];
        return bytes;
    }
    void png(id<MTLTexture> t,const char *path)const {
        auto data=read(t);
        for(size_t k=0;k<data.size();k+=4)std::swap(data[k],data[k+2]);
        unsigned char* p=data.data();
        int width=int(t.width),height=int(t.height);
        auto img=[[NSBitmapImageRep alloc] initWithBitmapDataPlanes:&p pixelsWide:width pixelsHigh:height bitsPerSample:8 samplesPerPixel:4 hasAlpha:YES isPlanar:NO colorSpaceName:NSDeviceRGBColorSpace bytesPerRow:width*4 bitsPerPixel:32];
        auto out=[img representationUsingType:NSBitmapImageFileTypePNG properties:@{}];
        if(![out writeToFile:[NSString stringWithUTF8String:path] atomically:YES])
            throw std::runtime_error("Could not write PNG");
    }
};
}
