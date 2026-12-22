#pragma once
// Included by Renderer.hpp, inside namespace sw after the draw buffer definitions.
// The test supplements the cove's primary direct-light lookup. Reflection,
// water, fog, moving tools and particles retain their existing raster passes.
struct RaySun {
    using Geo=MTLAccelerationStructureTriangleGeometryDescriptor;
    using Type=MTLPrimitiveAccelerationStructureDescriptor;
    using Cmd=id<MTLCommandBuffer>;
    static constexpr int ntiles=Bed::across*Bed::down;
    struct Group {
        id<MTLAccelerationStructure> bvh=nil;
        id<MTLBuffer> inputIndices=nil,packed=nil,scratch=nil;
        std::vector<unsigned> roots,stems;
        std::vector<int> patches;
        std::vector<int> counts;
        bool fixed=false,dirty=true;
    };
    int mode=0;
    int lastBed=-1,lastGrass=-1;
    int builds=0,refits=0;
    double startupCPU=0,startupGPU=0;
    std::array<int,ntiles> revisions{};
    std::vector<Group> groups;
    std::vector<float> oldCut;
    id<MTLDevice> device=nil;
    id<MTLAccelerationStructure> tlas=nil;
    id<MTLBuffer> instances=nil,immutable=nil,tlasScratch=nil;
    id<MTLComputePipelineState> gather=nil;
    Cmd update=nil;
    size_t fixedCount=0;
    bool tiled()const{return mode>=2;}
    // Mode 4 uses only small local occluders. The global light map still
    // handles trees, cliffs and the terrain outside the editable bed.
    int offset()const{return mode==4?0:1;}
    size_t triangles=0;
    int which(int cell)const{
        return tiled()?offset()+Bed::block(cell%Bed::cols,cell/Bed::cols):0;
    }
    template<class T> id<MTLBuffer> upload(const std::vector<T>& input)const{
        if(input.empty())return nil;
        auto b=[device newBufferWithBytes:input.data() length:input.size()*sizeof(T) options:MTLResourceStorageModeShared];
        if(!b)throw std::runtime_error("Cannot allocate ray input buffer");
        return b;
    }
    void initialize(id<MTLDevice> dev,id<MTLLibrary> lib,int method){
        device=dev;mode=method;
        if(!mode)return;
        if(![device supportsRaytracing]||![device supportsRaytracingFromRender])
            throw std::runtime_error("Ray query from fragment shaders is unavailable on this GPU");
        NSError *err=nil;
        gather=[device newComputePipelineStateWithFunction:[lib newFunctionWithName:@"gatherPositions"] error:&err];
        if(!gather)throw std::runtime_error(err.localizedDescription.UTF8String);
    }
    void partition(const World& w){
        if(!mode)return;
        double start=seconds();
        groups.clear();groups.resize(tiled()?ntiles+offset():1);
        groups[0].fixed=mode!=4;
        struct Triple {float x,y,z;};
        std::vector<Triple> fixed;
        for(size_t k=0;k<w.props.v.size();k+=3){
            auto& v=w.props.v[k];
            int cell=int(v.attrs>>16)-1;
            for(int j=0;j<3;j++){
                const auto& p=w.props.v[k+j];
                if(int(p.attrs>>16)-1!=cell)throw std::runtime_error("A triangle is split across two support anchors");
                if(cell<0&&!groups[0].fixed)continue;
                if(cell<0)fixed.push_back({p.x,p.y,p.z});
                else groups[which(cell)].roots.push_back(unsigned(k+j));
            }
        }
        immutable=upload(fixed);fixedCount=fixed.size();
        for(size_t i=0;i<w.meadow.stems.size();i++)
            groups[which(w.meadow.stems[i].cell)].stems.push_back(unsigned(i));
        for(int i=0;i<ntiles;i++)groups[tiled()?i+offset():0].patches.push_back(i);
        std::vector<MTLAccelerationStructureInstanceDescriptor> top(groups.size());
        size_t i=0;
        for(auto& g:groups){
            std::vector<unsigned> ids=g.roots;
            ids.insert(ids.end(),g.stems.begin(),g.stems.end());
            g.inputIndices=upload(ids);
            size_t bytes=12*(g.roots.size()+18*g.stems.size());
            if(bytes)g.packed=[device newBufferWithLength:bytes options:MTLResourceStorageModePrivate];
            auto& desc=top[i];
            for(int c=0;c<3;c++)desc.transformationMatrix.columns[c][c]=1;
            desc.mask=0xff;
            desc.options=MTLAccelerationStructureInstanceOptionOpaque;
            desc.accelerationStructureIndex=uint32_t(i++);
        }
        size_t n=groups[0].fixed?w.land.v.size()+fixedCount:0;
        for(const auto& g:groups)n+=g.roots.size()+18*g.stems.size();
        for(const auto& p:w.bed.patches)n+=p.mesh.v.size();
        triangles=n/3;
        oldCut=w.meadow.retained;
        instances=upload(top);
        lastBed=-1;lastGrass=-1;
        startupCPU=(seconds()-start)*1000.;
    }
    void mark(const World& w){
        if(lastBed!=w.bed.revision){
            lastBed=w.bed.revision;
            for(int j=0;j<ntiles;j++)if(revisions[j]!=w.bed.patches[j].revision){
                revisions[j]=w.bed.patches[j].revision;
                groups[tiled()?j+offset():0].dirty=true;
            }
        }
        if(lastGrass!=w.meadow.revision){
            lastGrass=w.meadow.revision;
            for(size_t i=0;i<oldCut.size();i++)if(w.meadow.retained[i]!=oldCut[i]){
                groups[which(w.meadow.stems[i].cell)].dirty=true;
                oldCut[i]=w.meadow.retained[i];
            }
        }
    }
    template<class Pipeline>
    void writeVertices(Pipeline& r, const Uniforms& u,Cmd cmd){
        auto e=[cmd computeCommandEncoder];
        e.label=@"Ray caster positions";
        [e setComputePipelineState:gather];
        [e setBuffer:r.objects.vertices offset:0 atIndex:0];
        [e setBytes:&u length:sizeof(u) atIndex:1];
        [e setBuffer:r.supports offset:0 atIndex:2];
        [e setBuffer:r.retained offset:0 atIndex:3];
        [e setBuffer:r.stems offset:0 atIndex:4];
        for(auto& g:groups)if(g.dirty&&g.inputIndices){
            unsigned n=unsigned(g.roots.size());
            [e setBuffer:g.inputIndices offset:0 atIndex:5];
            [e setBuffer:g.packed offset:0 atIndex:6];
            [e setBytes:&n length:sizeof(n) atIndex:7];
            [e dispatchThreads:MTLSizeMake(n+18*g.stems.size(),1,1) threadsPerThreadgroup:MTLSizeMake(128,1,1)];
        }
        [e endEncoding];
    }
    void grow(id<MTLBuffer> __strong& buffer,size_t bytes){
        if(bytes&&buffer.length<bytes){
            buffer=[device newBufferWithLength:bytes options:MTLResourceStorageModePrivate];
            if(!buffer)throw std::runtime_error("No BVH scratch memory");
        }
    }
    template<class Pipeline>
    void build(Pipeline& r,Group& g,id<MTLAccelerationStructureCommandEncoder> e){
        auto desc=[Type descriptor];
        if(!g.fixed||!tiled())desc.usage=MTLAccelerationStructureUsageRefit;
        NSMutableArray* list=[NSMutableArray array];
        std::vector<int> counts;
        auto add=[&](id<MTLBuffer> buf,size_t vertices,size_t stride){
            if(!vertices)return;
            auto geom=[Geo descriptor];
            geom.vertexBuffer=buf;
            geom.vertexFormat=MTLAttributeFormatFloat3;
            geom.vertexStride=stride;
            geom.triangleCount=vertices/3;
            geom.opaque=YES;
            [list addObject:geom];
            counts.push_back(int(vertices));
        };
        if(g.fixed){add(r.terrain.vertices,r.terrain.count,sizeof(Vertex));add(immutable,fixedCount,12);}
        if(g.packed)add(g.packed,g.roots.size()+18*g.stems.size(),12);
        for(int i:g.patches)add(r.edits[i].vertices,r.edits[i].count,sizeof(Vertex));
        desc.geometryDescriptors=list;
        auto sizes=[device accelerationStructureSizesWithDescriptor:desc];
        bool canRefit=g.bvh&&g.counts==counts&&g.bvh.size>=sizes.accelerationStructureSize;
        if(canRefit){
            grow(g.scratch,sizes.refitScratchBufferSize);
            [e refitAccelerationStructure:g.bvh descriptor:desc destination:nil scratchBuffer:g.scratch scratchBufferOffset:0];
            ++refits;
        }else{
            if(!g.bvh||g.bvh.size<sizes.accelerationStructureSize)
                g.bvh=[device newAccelerationStructureWithSize:sizes.accelerationStructureSize];
            if(!g.bvh)throw std::runtime_error("Cannot allocate triangle acceleration structure");
            grow(g.scratch,sizes.buildScratchBufferSize);
            [e buildAccelerationStructure:g.bvh descriptor:desc scratchBuffer:g.scratch scratchBufferOffset:0];
            ++builds;
        }
        g.counts=std::move(counts);
        g.dirty=false;
        // A fixed partition is never rebuilt in this frozen scene.
        // The command buffer retains all of its inputs until completion.
        if(g.fixed&&tiled()){g.scratch=nil;immutable=nil;}
    }
    template<class Pipeline>
    void prepare(Pipeline& r,const World& w,const Uniforms& u){
        builds=refits=0;
        update=nil;
        if(!mode)return;
        mark(w);
        bool any=false;
        for(auto& g:groups)any|=g.dirty;
        if(!any)return;
        update=[r.queue commandBuffer];
        update.label=@"Caster BVHs";
        writeVertices(r,u,update);
        auto e=[update accelerationStructureCommandEncoder];
        for(auto& g:groups)if(g.dirty)build(r,g,e);
        [e endEncoding];
        e=[update accelerationStructureCommandEncoder];
        auto top=[MTLInstanceAccelerationStructureDescriptor descriptor];
        NSMutableArray* children=[NSMutableArray arrayWithCapacity:groups.size()];
        for(auto& g:groups)[children addObject:g.bvh];
        top.instancedAccelerationStructures=children;
        top.instanceCount=groups.size();
        top.instanceDescriptorBuffer=instances;
        auto sizes=[device accelerationStructureSizesWithDescriptor:top];
        grow(tlasScratch,sizes.buildScratchBufferSize);
        if(!tlas||tlas.size<sizes.accelerationStructureSize)tlas=[device newAccelerationStructureWithSize:sizes.accelerationStructureSize];
        [e buildAccelerationStructure:tlas descriptor:top scratchBuffer:tlasScratch scratchBufferOffset:0];
        [e endEncoding];
        [update commit];
    }
    void bind(id<MTLRenderCommandEncoder> e)const{
        if(!mode)return;
        [e setFragmentAccelerationStructure:tlas atBufferIndex:6];
        for(const auto& g:groups)[e useResource:g.bvh usage:MTLResourceUsageRead stages:MTLRenderStageFragment];
    }
    double gpuSpan(Cmd cmd)const{
        // Successive command buffers can have overlapping GPU timestamps.
        // The difference spans both without double charging the overlap.
        auto first=cmd.GPUStartTime;
        if(update)first=std::min(first,update.GPUStartTime);
        return (cmd.GPUEndTime-first)*1000.;
    }
    double gpuMillis()const{
        if(!update)return 0.;
        if(update.error)throw std::runtime_error(update.error.localizedDescription.UTF8String);
        return (update.GPUEndTime-update.GPUStartTime)*1000.;
    }
};
