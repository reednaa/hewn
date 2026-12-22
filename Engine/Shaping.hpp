#pragma once
#include "MaterialCells.hpp"
#include "FracturePatch.hpp"
#include <bit>

namespace sw::shaping {

inline V3 xyz(const Vertex& v){return {v.x,v.y,v.z};}
// A direct-mapped cache uses the high bits to find a likely repeat.
// Always compare the actual coordinates before dropping a vertex.
inline uint32_t pointHash(V3 p){
    return std::bit_cast<uint32_t>(p.x)*0x9e3779b9u
          +std::bit_cast<uint32_t>(p.y)*0x52dce729u
          +std::bit_cast<uint32_t>(p.z)*0x85ebca6bu;
}
inline V3 normal(const Vertex& v){
    return unit(V3{float(v.normal&255),float((v.normal>>8)&255),float((v.normal>>16)&255)}-127.5f);
}
struct Frame {
    V3 origin{},x=X,y=Y,z=Z;
    V3 direction(V3 p)const{return x*p.x+y*p.y+z*p.z;}
    V3 point(V3 p)const{return origin+direction(p);}
};
inline Frame combined(const Frame& a,const Frame& b){
    return {a.point(b.origin),a.direction(b.x),a.direction(b.y),a.direction(b.z)};
}
inline V3 inversePoint(const Frame& f,V3 p){
    auto v=p-f.origin;
    return {simd_dot(v,f.x),simd_dot(v,f.y),simd_dot(v,f.z)};
}
inline Frame along(V3 center,V3 axis,V3 reference=X){
    V3 y=unit(axis);
    if(fabsf(simd_dot(y,reference))>.98f)reference=fabsf(y.z)<.8f?Z:Y;
    V3 z=unit(cross(reference,y));
    return {center,cross(y,z),y,z};
}
// A planar cut repeats a single packed normal across many vertices.
// Keep its rotated encoding until the material normal changes.
inline void rigidVertices(Vertex* dst,const Vertex* src,size_t count,const Frame& frame){
    uint32_t prior=0,encoded=0;
    for(size_t i=0;i<count;i++){
        auto& v=src[i];
        if(!i||v.normal!=prior){
            prior=v.normal;
            encoded=Vertex::encode(frame.direction(normal(v)));
        }
        V3 p=frame.point(xyz(v));
        dst[i].x=p.x;dst[i].y=p.y;dst[i].z=p.z;
        dst[i].albedo=v.albedo;dst[i].attrs=v.attrs;dst[i].normal=encoded;
    }
}
inline void rigid(Mesh& g,const Vertex* src,size_t count,const Frame& frame){
    if(!count)return;
    size_t start=g.v.size();
    g.v.resize(start+count);
    rigidVertices(g.v.data()+start,src,count,frame);
}
inline void rigid(Mesh& g,const Mesh& src,const Frame& frame){
    rigid(g,src.v.data(),src.v.size(),frame);
}
template<class F>
inline void deform(Mesh& g,const Mesh& src,F mapping){
    for(size_t k=0;k+2<src.v.size();k+=3){
        auto* v=&src.v[k];
        V3 a=mapping(xyz(v[0])),b=mapping(xyz(v[1])),c=mapping(xyz(v[2]));
        V3 n=face(a,b,c);
        if(simd_dot(normal(v[0]),face(xyz(v[0]),xyz(v[1]),xyz(v[2])))<0)n=-n;
        g.v.emplace_back(a,n,v[0].albedo,v[0].attrs);
        g.v.emplace_back(b,n,v[1].albedo,v[1].attrs);
        g.v.emplace_back(c,n,v[2].albedo,v[2].attrs);
    }
}

struct Extents {
    V3 lo{INFINITY,INFINITY,INFINITY},hi{-INFINITY,-INFINITY,-INFINITY};
    void add(V3 p){lo=simd_min(lo,p);hi=simd_max(hi,p);}
    V3 size()const{return hi-lo;}
    V3 mid()const{return .5f*(lo+hi);}
};
inline Extents bounds(const Mesh& m){
    Extents b;
    for(auto& v:m.v)b.add(xyz(v));
    return b;
}
inline double area(const Mesh& m){
    double total=0;
    for(size_t i=0;i<m.v.size();i+=3){
        V3 p=xyz(m.v[i]);
        total+=.5*simd_length(cross(xyz(m.v[i+1])-p,xyz(m.v[i+2])-p));
    }
    return total;
}
inline double volumeEstimate(const Mesh& m){
    // Exact for a closed convex body. For an open or branched source use
    // these tetrahedra as weights, then apportion its measured mass once.
    V3 mid=bounds(m).mid();
    double total=0;
    for(size_t i=0;i<m.v.size();i+=3){
        V3 a=xyz(m.v[i])-mid,b=xyz(m.v[i+1])-mid,c=xyz(m.v[i+2])-mid;
        total+=fabs(simd_dot(a,cross(b,c)))/6.;
    }
    return total;
}
struct Scar { V3 p,q; C color;uint32_t material; };
struct Split {
    Mesh left,right;
    std::vector<Scar> seams;
    size_t surfaceLeft=0,surfaceRight=0;
    double oldArea=0,leftArea=0,rightArea=0,bondArea=0;
    bool ok()const{return surfaceLeft>0&&surfaceRight>0;}
};

// A blow can wander out to the skin. A guide holds the rim closer to
// the intended line, and a scraping edge constrains the whole path.
enum class Method { Strike, Guided, Scrape };
struct Section {
    cells::Structure stock;
    Method method;
    float room;
    Section(const Artifact& a,const Mesh& m,V3 n,float offset,Method how):stock(a),method(how){
        float low=INFINITY,high=-INFINITY;
        for(auto& v:m.v){
            float d=simd_dot(xyz(v),n)-offset;
            low=std::min(low,d);high=std::max(high,d);
        }
        room=.45f*std::max(0.f,std::min(-low,high));
    }
    cells::Structure::Crossing sample(V3 p,V3 axis)const{
        auto hit=stock.crossing(p,axis);
        hit.height=std::clamp(hit.height,-room,room);
        if(method==Method::Scrape)hit.height*=.08f;
        else if(method==Method::Guided)hit.height*=.62f;
        return hit;
    }
    V3 intersect(V3 a,V3 b,float da,float db,V3 n)const{
        if(da>0)return intersect(b,a,db,da,n);
        float t=-da/(db-da);
        V3 p=blend(a,b,t);
        if(method==Method::Guided||t==0||t==1)return p;
        // Keep the intersection on this physical edge, even at grazing
        // incidence. Both incident triangles use the same traversal.
        float travel=.45f*std::min(t,1-t);
        float shift=sample(p,n).height/std::max(db-da,simd_distance(a,b)*.45f);
        return blend(a,b,t+std::clamp(shift,-travel,travel));
    }
    void cap(Split& cut,const std::vector<V3>& chain,V3 center,V3 n,float offset,C tint,uint32_t attr)const{
        struct Point {V3 p;float cost;};
        auto project=[&](V3 p){return p+n*(offset-simd_dot(p,n));};
        center=project(center);
        float radius=0;
        for(auto p:chain)radius=std::max(radius,simd_length((p-center)/stock.scale));
        auto lift=[&](V3 p,bool boundary){
            V3 q=project(p);
            auto hit=sample(q,n);
            return Point{boundary?p:q+n*hit.height,hit.resistance};
        };
        auto emit=[&](Point a,Point b,Point c){
            V3 normal=cross(b.p-a.p,c.p-a.p);
            float twice=simd_length(normal);
            if(twice<1.e-12f)return;
            if(simd_dot(normal,n)<0){std::swap(b,c);normal=-normal;}
            normal/=twice;
            cut.bondArea+=double(twice)*(a.cost+b.cost+c.cost)/6.;
            cut.left.tri(a.p,b.p,c.p,tint,attr,normal);
            cut.right.tri(a.p,c.p,b.p,tint,attr,-normal);
        };
        if(method==Method::Strike){
            // Sample across the section at bundle spacing. Cap the number
            // of samples along either dimension on very large sections.
            V3 u=unit(cross(fabsf(n.y)<.9f?Y:X,n)),v=cross(n,u);
            float du=1/simd_length(u/stock.scale),dv=1/simd_length(v/stock.scale);
            FracturePatch patch;
            patch.points.push_back({});
            V2 low{},high{};
            for(auto p:chain){
                V2 q{simd_dot(p-center,u)/du,simd_dot(p-center,v)/dv};
                patch.points.push_back(q);
                low=simd_min(low,q);high=simd_max(high,q);
            }
            if(patch.start()){
                std::vector<Point> points{lift(center,false)};
                for(size_t j=1;j<patch.points.size();j++)points.push_back(lift(chain[j-1],true));
                int nx=std::clamp(int(ceilf(high.x-low.x)),1,22);
                int ny=std::clamp(int(ceilf(high.y-low.y)),1,22);
                V2 step=(high-low)/V2{float(nx),float(ny)};
                for(int y=0;y<ny;y++)for(int x=0;x<nx;x++){
                    V2 q=low+step*V2{x+.5f,y+.5f};
                    V3 p=center+u*(du*q.x)+v*(dv*q.y);
                    V3 local=stock.local(p);
                    V3 seed=stock.field.site(stock.field.address(local));
                    V3 delta=(seed-local)*stock.scale;
                    q+=simd_clamp(V2{simd_dot(delta,u)/du,simd_dot(delta,v)/dv},-.35f*step,.35f*step);
                    if(simd_length_squared(q/step)<.12f||!patch.insert(q))continue;
                    points.push_back(lift(center+u*(du*q.x)+v*(dv*q.y),false));
                }
                for(auto f:patch.faces)emit(points[f.a],points[f.b],points[f.c]);
                return;
            }
        }
        // Guided cuts have a fixed edge. Sample inward from each actual
        // rim vertex. A scrape only spans the narrow strip under the edge.
        int rings=method==Method::Scrape?1:std::clamp(int(ceilf(radius*.5f)),2,8);
        std::array<Point,9> prev{},cur{};
        cur[0]=prev[0]=lift(center,false);
        for(size_t j=0;j<chain.size();j++){
            for(int k=1;k<=rings;k++){
                cur[k]=k==rings?lift(chain[j],true):lift(blend(center,project(chain[j]),float(k)/rings),false);
                if(!j)continue;
                emit(prev[k-1],prev[k],cur[k]);
                if(k>1)emit(prev[k-1],cur[k],cur[k-1]);
            }
            prev=cur;
        }
    }
};

// Clip actual triangles. Untouched faces keep their vertex records. Each
// severed face contributes a segment to the new surfaces on both halves.
inline Split cleave(const Mesh& original,V3 axis,float offset,const Section* section=nullptr){
    Split cut;
    for(size_t i=0;i+2<original.v.size();i+=3){
        const Vertex* src=&original.v[i];
        V3 p[3]={xyz(src[0]),xyz(src[1]),xyz(src[2])};
        float d[3];
        int side=0;
        for(int j=0;j<3;j++){
            d[j]=simd_dot(p[j],axis)-offset;
            if(d[j]>0)side|=1<<j;
        }
        if(side==0||side==7){
            auto& dst=(side?cut.right:cut.left).v;
            dst.insert(dst.end(),src,src+3);
            continue;
        }
        V3 hit[2]{};
        for(int which=0;which<2;which++){
            V3 polygon[5]{};
            int n=0,m=0;
            for(int j=0;j<3;j++){
                int k=(j+1)%3;
                if((d[j]>0)==bool(which))polygon[n++]=p[j];
                if((d[j]>0)!=(d[k]>0)){
                    V3 contact=section?section->intersect(p[j],p[k],d[j],d[k],axis):
                        blend(p[j],p[k],d[j]/(d[j]-d[k]));
                    polygon[n++]=contact;
                    hit[m++]=contact;
                }
            }
            auto& dst=which?cut.right:cut.left;
            for(int j=1;j+1<n;j++){
                if(simd_length_squared(cross(polygon[j]-polygon[0],polygon[j+1]-polygon[0]))<1.e-24f)continue;
                dst.tri(polygon[0],polygon[j],polygon[j+1],src[0].albedo,src[0].attrs,normal(src[0]));
            }
        }
        if(simd_distance_squared(hit[0],hit[1])>1e-16f)
            cut.seams.push_back({hit[0],hit[1],src[0].albedo,src[0].attrs});
    }
    cut.surfaceLeft=cut.left.v.size();cut.surfaceRight=cut.right.v.size();
    cut.oldArea=area(original);cut.leftArea=area(cut.left);cut.rightArea=area(cut.right);
    // Cap each continuous intersection separately, so independent twigs
    // never acquire a solid sheet between them when both cross the plane.
    std::vector<bool> used(cut.seams.size());
    axis=unit(axis);
    for(size_t k=0;k<cut.seams.size();k++)if(!used[k]){
        used[k]=true;
        auto& first=cut.seams[k];
        std::vector<V3> chain{first.p,first.q};
        auto joined=[](V3 a,V3 b){return simd_distance_squared(a,b)<1.e-12f;};
        bool done=false;
        while(!done){
            done=true;
            for(size_t j=0;j<cut.seams.size();j++){
                if(used[j])continue;
                auto& s=cut.seams[j];
                if(joined(chain.back(),s.p))chain.push_back(s.q);
                else if(joined(chain.back(),s.q))chain.push_back(s.p);
                else if(joined(chain.front(),s.p))chain.insert(chain.begin(),s.q);
                else if(joined(chain.front(),s.q))chain.insert(chain.begin(),s.p);
                else continue;
                used[j]=true;
                done=joined(chain.back(),chain.front());
                break;
            }
        }
        if(chain.size()<3)continue;
        V3 center{};
        for(auto& p:chain)center+=p;
        center/=float(chain.size());
        C inner=mixColor(first.color,(first.material&255)==Stone?0xacbace:0xf6c27a,.42f);
        if(section){
            section->cap(cut,chain,center,axis,offset,inner,first.material);
            continue;
        }
        for(size_t j=1;j<chain.size();j++){
            V3 a=chain[j-1],b=chain[j];
            if(simd_dot(cross(a-center,b-center),axis)<0)std::swap(a,b);
            cut.left.tri(center,a,b,inner,first.material,axis);
            cut.right.tri(center,b,a,inner,first.material,-axis);
        }
    }
    return cut;
}
inline Split fracture(const Artifact& a,const Mesh& mesh,V3 n,float offset,Method how=Method::Strike){
    Section section(a,mesh,n,offset,how);
    return cleave(mesh,n,offset,&section);
}
inline void center(Mesh& m,V3 mid){
    for(auto& v:m.v){v.x-=mid.x;v.y-=mid.y;v.z-=mid.z;}
}
inline std::shared_ptr<Artifact> fragment(ArtifactRef original,Mesh mesh,int index,Item type,int mass){
    auto p=std::make_shared<Artifact>();
    p->id=specimenId(original->id,0xb100u+index+uint32_t(type)*16u);
    p->item=type;p->grams=mass;
    p->seed=hash32(original->seed+index);
    p->parts.push_back(original);
    auto ext=bounds(mesh);
    p->length=std::max(.0001f,ext.size().y);
    p->diameter=std::max(ext.size().x,ext.size().z);
    p->flex=original->flex;p->curve=original->curve;
    if(type==Item::Stick)p->diameter=original->diameter*.57f;
    p->cellSeed=cells::seed(*original);p->cellOrigin=original->cellOrigin+ext.mid();
    center(mesh,ext.mid());
    p->shape=std::move(mesh);
    return p;
}
inline Stock thirds(ArtifactRef src,Item type,V3 axis,bool strip){
    if(!src||src->shape.v.empty()||src->grams<3)return {};
    axis=unit(axis);
    float lo=INFINITY,hi=-INFINITY;
    for(const auto& v:src->shape.v){
        float p=simd_dot(axis,xyz(v));
        lo=std::min(lo,p);hi=std::max(hi,p);
    }
    float a=blend(lo,hi,.33f),b=blend(lo,hi,.67f);
    if(strip){
        // The cutting guides follow the shaft, avoiding the outer extent
        // of forks. Off-axis growth remains on the side it came from.
        a=std::max(lo+.00001f,-src->diameter*shaftCutRatio);
        b=std::min(hi-.00001f,src->diameter*shaftCutRatio);
        if(a>=b){a=blend(lo,hi,.33f);b=blend(lo,hi,.67f);}
    }
    auto first=fracture(*src,src->shape,axis,a,Method::Guided);
    if(!first.ok())return {};
    auto second=fracture(*src,first.right,axis,b,Method::Guided);
    if(!second.ok())return {};
    Mesh shards[3]={std::move(first.left),std::move(second.left),std::move(second.right)};
    double weights[3]{},total=0;
    for(int i=0;i<3;i++){
        weights[i]=std::max(1.e-12,volumeEstimate(shards[i]));
        total+=weights[i];
    }
    Stock result;
    auto matter=src->matter;
    int left=src->grams;
    for(int i=0;i<3;i++){
        int part=i==2?left:std::clamp(int(std::lround(weights[i]/total*left)),1,left-2+i);
        auto child=fragment(src,std::move(shards[i]),i,type,part);
        // Preserve the sub-gram remainder exactly through secondary knapping.
        if(i==2)child->extraMg=src->extraMg;
        child->matter=partition(matter,int64_t(left)*1000+src->extraMg,child->milligrams());
        result.push_back(child);
        left-=part;total-=weights[i];
    }
    return result;
}
}
