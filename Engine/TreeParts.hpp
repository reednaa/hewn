#pragma once
#include "Artifact.hpp"
#include <bit>
#include <limits>

namespace sw::treeparts {

struct Cut {
    int limb=-1;
    float along=0;
    V3 p{},axis{};
    float radius=0;
    bool valid()const{return limb>=0&&along>=0.f&&along<1.f&&radius>0;}
};
struct Measure {
    V3 a{},b{};
    float length=0,diameter=0,volume=0,mass=0,curve=0;
    int branches=0;
    bool trunk=false;
    uint64_t origin=0;
};

inline void record(Mesh& m,uint64_t id){m.treeId=id;}

inline float projection(const TreeLimb& l,V3 p){
    V3 d=l.b-l.a;
    return simd_dot(d,p-l.a)/std::max(1.e-14f,simd_length_squared(d));
}
inline V3 point(const Vertex& v){return {v.x,v.y,v.z};}
inline bool finite(V3 v){return std::isfinite(v.x)&&std::isfinite(v.y)&&std::isfinite(v.z);}

// A regular polygon taper has area n*sin(2*pi/n)*r^2/2. Integrate that
// actual section along the limb, including a taper that ends at a point.
inline float volume(const TreeLimb& l){
    if(l.role==TreeRole::Foliage||l.sides<3)return 0;
    if(l.netVolume>0)return l.netVolume;
    float k=l.sides*sinf(tau/l.sides)/6.f;
    return k*simd_distance(l.a,l.b)*(sq(l.r0)+l.r0*l.r1+sq(l.r1));
}
inline uint32_t weight(const Mesh& m,const TreeLimb& l){
    if(l.role==TreeRole::Foliage){
        float area=0;
        for(unsigned i=l.first;i<l.first+l.count;i+=3){
            V3 a=point(m.v[i]);
            area+=.5f*simd_length(cross(point(m.v[i+1])-a,point(m.v[i+2])-a));
        }
        return uint32_t(lroundf(area*34.f));
    }
    // Density is seeded once per living tree. Subdivision divides the
    // measured integer mass, so repeated cuts cannot duplicate a gram.
    float density=410.f+float(hash32(uint32_t(m.treeId)^uint32_t(m.treeId>>32))%153);
    return uint32_t(std::max(1L,lroundf(volume(l)*density*1000.f)));
}

inline int tag(Mesh& m,int parent,TreeRole role,V3 a,V3 b,float r0,float r1,uint32_t sides,size_t first){
    if(!m.treeId)return -1;
    TreeLimb l;
    l.a=a;l.b=b;l.r0=r0;l.r1=r1;l.sides=sides;
    l.role=role;l.parent=parent;l.first=uint32_t(first);
    l.count=uint32_t(m.v.size()-first);
    l.uid=uint32_t(m.limbs.size());
    if(parent>=0)l.attach=saturate(projection(m.limbs[parent],a));
    l.grams=weight(m,l);
    m.limbs.push_back(l);
    return int(l.uid);
}
inline int rod(Mesh& m,int parent,TreeRole role,V3 a,V3 b,float r0,float r1,int sides,C color){
    size_t first=m.v.size();
    m.rod(a,b,r0,r1,sides,color,Timber);
    return tag(m,parent,role,a,b,r0,r1,sides,first);
}
inline void foliage(Mesh& m,int parent,V3 attachment,size_t first){
    tag(m,parent,TreeRole::Foliage,attachment,attachment,0,0,0,first);
}

// Each range is owned exactly once and parents precede children. This is
// also a cheap structural check for a loaded or partially processed tree.
inline bool valid(const Mesh& m){
    if(!m.treeId||m.limbs.empty()||m.limbs[0].role==TreeRole::Foliage)return false;
    size_t at=0;
    uint64_t grams=0;
    for(size_t i=0;i<m.limbs.size();i++){
        const auto& l=m.limbs[i];
        if(!l.count||l.first!=at||l.count%3||l.role>TreeRole::Foliage)return false;
        if(i==0?l.parent!=-1:l.parent<0||size_t(l.parent)>=i)return false;
        if(!(l.u0>=0&&l.u0<l.u1&&l.u1<=1&&l.attach>=0&&l.attach<=1))return false;
        if(!finite(l.a)||!finite(l.b))return false;
        if(l.parent>=0&&m.limbs[l.parent].role==TreeRole::Foliage)return false;
        if(i>0&&l.uid<=m.limbs[i-1].uid)return false;
        if(l.extraMg>=1000||(l.role!=TreeRole::Foliage&&l.extraMg))return false;
        if((grams+=l.milligrams())>uint64_t(std::numeric_limits<int>::max())*1000)return false;
        if(l.role!=TreeRole::Foliage){
            if(l.sides<3||l.sides>16||!l.grams||!(l.r0>0&&l.r1>=0&&l.r0<10&&l.r1<10))return false;
            float len2=simd_length_squared(l.b-l.a);
            if(!(len2>=1.e-10f&&len2<1.e6f))return false;
            if(!(l.netVolume>=0&&l.netVolume<1.e6f))return false;
            if(l.netVolume>0){
                if(l.faces||l.quads)return false;
            }else if(!l.faces){
                if(l.quads||l.count!=l.sides*(l.r1>0?9:3))return false;
            }else{
                if(l.faces!=l.sides&&l.faces!=2*l.sides)return false;
                if(l.faces<32&&l.quads>>l.faces)return false;
                if(3*(l.faces+std::popcount(l.quads))>l.count)return false;
            }
        }else if(l.sides||l.faces||l.quads||l.r0!=0||l.r1!=0||l.netVolume!=0)return false;
        at+=l.count;
    }
    return at==m.v.size();
}

inline Cut cutAt(const Mesh& m,int index,float along){
    if(index<0||size_t(index)>=m.limbs.size()||!std::isfinite(along))return {};
    const auto& l=m.limbs[index];
    if(l.role==TreeRole::Foliage)return {};
    float length=simd_distance(l.b,l.a);
    // A lateral branch can come off at its true junction. A terminal
    // cap and a point at the base of an already loose piece are not cuts.
    if((1.f-along)*length<.012f||along*length<-.002f)return {};
    if(along*length<.012f){
        if(l.parent<0||l.role==TreeRole::Trunk)return {};
        along=0;
    }else if(l.grams<2)return {};
    float radius=blend(l.r0,l.r1,along);
    if(radius<.001f)return {};
    return {index,along,blend(l.a,l.b,along),unit(l.b-l.a),radius};
}

// localHit is the point on the original world-space tree before rigid
// motion. A known triangle narrows the choice at a crowded fork.
inline Cut locate(const Mesh& m,V3 localHit,int firstVertex=-1){
    if(!finite(localHit))return {};
    Cut hit{};
    float best=1.e9f;
    for(size_t i=0;i<m.limbs.size();i++){
        const auto& l=m.limbs[i];
        if(l.role==TreeRole::Foliage)continue;
        if(firstVertex>=0&&(uint32_t(firstVertex)<l.first||uint32_t(firstVertex)>=l.first+l.count))continue;
        float along=projection(l,localHit);
        Cut trial=cutAt(m,int(i),along);
        if(!trial.valid())continue;
        float radial=simd_distance(trial.p,localHit);
        if(radial>trial.radius+.028f)continue;
        float error=std::min(radial,fabsf(trial.radius-radial)+.001f);
        if(error<best){best=error;hit=trial;}
    }
    return hit;
}

namespace detail {
// Cut only the hit timber. The same edge point feeds both new triangles
// and the exposed end grain. Uncrossed triangle records are never rebuilt.
struct Plane {
    Cut cut;
    std::vector<V3> ring;
    explicit Plane(Cut c):cut(c){}
    float distance(V3 p)const{
        float d=simd_dot(p-cut.p,cut.axis);
        return fabsf(d)<1.5e-6f?0.f:d;
    }
    void boundary(V3 p){
        for(auto q:ring)if(simd_length_squared(p-q)<1.e-12f)return;
        ring.push_back(p);
    }
    Vertex intercept(const Vertex& a,const Vertex& b,float da,float db){
        // Canonical order makes both windings of a shared edge agree.
        if(da>0)return intercept(b,a,db,da);
        V3 p=blend(point(a),point(b),da/(da-db));
        p-=cut.axis*simd_dot(p-cut.p,cut.axis);
        boundary(p);
        Vertex q=a;
        q.x=p.x;q.y=p.y;q.z=p.z;
        return q;
    }
    // Every original side triangle stays a triangle or a trapezoid
    // between parallel cuts. Ignore the temporary raster diagonal of a
    // trapezoid on the next cut, or each new cross section grows forever.
    bool polygon(const Vertex* v,int count,uint32_t face,
                 Mesh& left,TreeLimb& lo,Mesh& right,TreeLimb& hi){
        const Vertex* p[]={v,v+1,v+2,count==4?v+5:v};
        float d[4];
        for(int k=0;k<count;k++){
            d[k]=distance(point(*p[k]));
            if(d[k]==0)boundary(point(*p[k]));
        }
        Vertex edge[4]={v[0],v[0],v[0],v[0]};
        const Vertex *low[8],*high[8];
        int a=0,b=0;
        for(int k=0;k<count;k++){
            int j=(k+1)%count;
            if(d[k]<=0)low[a++]=p[k];
            if(d[k]>=0)high[b++]=p[k];
            if(d[k]*d[j]<0){
                edge[k]=intercept(*p[k],*p[j],d[k],d[j]);
                low[a++]=high[b++]=&edge[k];
            }
        }
        auto fan=[face](Mesh& m,TreeLimb& limb,const Vertex** pts,int n){
            if(n<3||n>4)return false;
            if(n==4)limb.quads|=1u<<face;
            for(int j=1;j+1<n;j++){
                m.v.push_back(*pts[0]);
                m.v.push_back(*pts[j]);
                m.v.push_back(*pts[j+1]);
            }
            return true;
        };
        return (cut.along==0||fan(left,lo,low,a))&&fan(right,hi,high,b);
    }
    bool timber(const Mesh& m,const TreeLimb& l,Mesh& left,TreeLimb& lo,Mesh& right,TreeLimb& hi){
        // An untouched rod interleaves each pair of sides with an end
        // triangle. After the first cut the end triangles come last.
        bool capped=!l.faces&&l.r1>0;
        lo.faces=hi.faces=l.faces?l.faces:l.sides*(capped?2:1);
        lo.quads=hi.quads=0;
        uint32_t cursor=l.first;
        for(uint32_t f=0;f<lo.faces;f++){
            bool quad=(l.quads>>f)&1;
            if(!polygon(m.v.data()+cursor,quad?4:3,f,left,lo,right,hi))return false;
            cursor+=quad?6:3;
            if(capped&&(f&1))cursor+=3;
        }
        // Both old ends are outside an interior cut. Carry them intact.
        for(uint32_t k=capped?l.first+6:cursor;k<l.first+l.count;k+=capped?9:3){
            const Vertex* v=m.v.data()+k;
            Mesh& out=distance(point(*v))<0?left:right;
            out.v.insert(out.v.end(),v,v+3);
        }
        return grain(left,right);
    }
    bool grain(Mesh& left,Mesh& right){
        if(ring.size()<3)return false;
        V3 n=cut.axis;
        V3 x=unit(cross(fabsf(n.y)<.91f?Y:X,n)),y=cross(n,x);
        auto angle=[&](V3 p){V3 v=p-cut.p;return atan2f(simd_dot(v,y),simd_dot(v,x));};
        std::sort(ring.begin(),ring.end(),[&](V3 a,V3 b){return angle(a)<angle(b);});
        auto slice=[&](Mesh& m,V3 a,V3 b,V3 normal){
            V3 u=blend(cut.p,a,.815f),v=blend(cut.p,b,.815f);
            V3 h=blend(cut.p,a,.412f),k=blend(cut.p,b,.412f);
            m.tri(a,b,v,0x9d6746,Timber,normal);
            m.tri(a,v,u,0x9d6746,Timber,normal);
            m.tri(u,v,k,0xe5b771,Handle,normal);
            m.tri(u,k,h,0xe5b771,Handle,normal);
            m.tri(h,k,cut.p,0xc48d56,Handle,normal);
        };
        for(size_t i=0;i<ring.size();i++){
            V3 a=ring[i],b=ring[(i+1)%ring.size()];
            if(cut.along>0)slice(left,a,b,n);
            slice(right,b,a,-n);
        }
        return true;
    }
};
}

// Only the crossed limb creates new vertices. Children follow their attachment
// along that limb, even when their tips or leaves reach back across the plane.
// Build both results first so an invalid cut never consumes either mesh.
template<class Sever>
inline bool splitWith(Mesh& source,Cut request,Mesh& distal,Sever sever,const WoodSplit* split=nullptr){
    if(&source==&distal||!distal.v.empty()||!distal.limbs.empty()||!distal.grids.empty()||!valid(source))return false;
    Cut cut=cutAt(source,request.limb,request.along);
    if(!request.valid()||!cut.valid()||!finite(request.p)||simd_length_squared(request.p-cut.p)>1.e-8f)return false;
    const int picked=cut.limb;
    const float t=cut.along;
    const WoodGrid* grain=nullptr;
    if(split){
        for(auto& g:source.grids)if(g.uid==source.limbs[picked].uid)grain=&g;
        if(!grain||int(split->height.size())!=grain->layer()||!t)return false;
    }
    std::vector<uint8_t> moves(source.limbs.size());
    std::vector<int> remap(source.limbs.size(),-1);
    Mesh low,high;
    low.treeId=high.treeId=source.treeId;
    size_t count=0;
    for(int i=0;i<int(source.limbs.size());i++){
        auto& l=source.limbs[i];
        moves[i]=l.parent==picked?(t==0||l.attach>t):(l.parent>=0&&moves[l.parent]);
        // A shoot rooted in a protruding fibre follows that fibre even
        // when the reference section would put it on the other piece.
        if(grain&&l.parent==picked){
            int id=grain->at(l.a);
            if(grain->solid(id))moves[i]=grain->iy(id)>=split->height[id%grain->layer()];
        }
        if(moves[i])count+=l.count;
    }
    low.v.reserve(source.v.size()-count+256);
    high.v.reserve(count+source.limbs[picked].count+256);
    int cutRoot=-1;
    for(int i=0;i<int(source.limbs.size());i++){
        const auto& l=source.limbs[i];
        if(i==picked){
            TreeLimb left=l,right=l;
            left.first=uint32_t(low.v.size());right.first=uint32_t(high.v.size());
            if(!sever(source,l,cut,low,left,high,right))return false;
            left.count=uint32_t(low.v.size())-left.first;
            right.count=uint32_t(high.v.size())-right.first;
            right.parent=-1;right.attach=0;
            if(t>0){
                left.b=right.a=cut.p;
                left.r1=right.r0=cut.radius;
                left.u1=right.u0=blend(l.u0,l.u1,t);
                float fraction=volume(left)/volume(l);
                left.grams=std::clamp(uint32_t(lroundf(l.grams*fraction)),1u,l.grams-1);
                right.grams=l.grams-left.grams;
                remap[i]=int(low.limbs.size());
                low.limbs.push_back(left);
            }
            cutRoot=int(high.limbs.size());
            high.limbs.push_back(right);
            continue;
        }
        Mesh& out=moves[i]?high:low;
        TreeLimb next=l;
        if(l.parent==picked){
            next.parent=moves[i]?cutRoot:remap[picked];
            next.attach=saturate(moves[i]?(l.attach-t)/(1.f-t):l.attach/t);
        }else if(l.parent>=0)next.parent=remap[l.parent];
        next.first=uint32_t(out.v.size());
        out.v.insert(out.v.end(),source.v.begin()+l.first,source.v.begin()+l.first+l.count);
        remap[i]=int(out.limbs.size());
        out.limbs.push_back(next);
    }
    for(const auto& g:source.grids){
        auto found=std::lower_bound(source.limbs.begin(),source.limbs.end(),g.uid,
            [](const TreeLimb& limb,uint32_t id){return limb.uid<id;});
        if(found==source.limbs.end()||found->uid!=g.uid)return false;
        int i=int(found-source.limbs.begin());
        if(i!=picked||t==0){
            (i==picked||moves[i]?high:low).grids.push_back(g);
            continue;
        }
        // Keep material coordinates stable in both children. A grid
        // address therefore still identifies the very same atom.
        int row=std::clamp(int(lroundf(g.local(cut.p).y/g.pitch)),0,g.ny);
        int k=row*g.layer();
        if(k<0||size_t(k)>g.state.size()||g.bonds.size()!=g.state.size())return false;
        auto& bottom=low.grids.emplace_back(g);
        auto& top=high.grids.emplace_back(g);
        if(split){
            if(split->row!=row)return false;
            split->retain(bottom,false);
            split->retain(top,true);
        }else{
            bottom.mask(0,row);
            top.mask(row,g.ny);
        }
    }
    if(!valid(low)||!valid(high))return false;
    source=std::move(low);
    distal=std::move(high);
    return true;
}
inline bool split(Mesh& source,Cut request,Mesh& distal){
    return splitWith(source,request,distal,[](const Mesh& m,const TreeLimb& l,Cut c,
                                          Mesh& low,TreeLimb& left,Mesh& high,TreeLimb& right){
        if(l.netVolume>0)return false;
        return detail::Plane(c).timber(m,l,low,left,high,right);
    });
}
inline bool split(Mesh& source,V3 localHit,Mesh& distal){
    return split(source,locate(source,localHit),distal);
}

inline int64_t milligrams(const Mesh& m){
    int64_t mg=0;
    for(auto& l:m.limbs)mg+=l.milligrams();
    return mg;
}
struct Frame {
    Measure size{};
    int grams=0;
    V3 center{},x=X,y=Y,z=Z;
    V3 rotate(V3 v)const{return {simd_dot(v,x),simd_dot(v,y),simd_dot(v,z)};}
    V3 unrotate(V3 v)const{return x*v.x+y*v.y+z*v.z;}
    V3 local(V3 p)const{return rotate(p-center);}
    V3 world(V3 p)const{return center+unrotate(p);}
};
inline Frame frame(const Mesh& m){
    Frame result{};
    auto& s=result.size;
    if(!valid(m))return result;
    const auto& root=m.limbs.front();
    s.a=root.a;
    s.origin=m.treeId;
    s.trunk=root.role==TreeRole::Trunk;
    // Follow the growing axis. Side shoots contribute their actual mass,
    // never extra length to a timber or to the back of a bow.
    int end=0;
    for(size_t i=0;i<m.limbs.size();i++){
        const auto& l=m.limbs[i];
        s.volume+=volume(l);
        if(l.parent==end&&(l.role==TreeRole::Trunk||l.role==TreeRole::Extension))end=int(i);
        if(l.parent>=0&&l.role==TreeRole::Branch)s.branches++;
    }
    s.b=m.limbs[end].b;
    int64_t mg=milligrams(m);
    result.grams=int(mg/1000);
    s.mass=mg*1.e-6f;
    s.length=simd_distance(s.a,s.b);
    if(s.length<1.e-6f)return {};
    result.y=(s.b-s.a)/s.length;
    V3 middle=result.center=(s.a+s.b)*.5f;
    V3 bend{};
    for(int k=end;k>=0;k=m.limbs[k].parent){
        const auto& l=m.limbs[k];
        float a=simd_dot(l.a-middle,result.y),b=simd_dot(l.b-middle,result.y);
        if(a<=0&&b>=0){
            float u=-a/std::max(.000001f,b-a);
            s.diameter=2*blend(l.r0,l.r1,u);
            bend=blend(l.a,l.b,u)-middle;
            bend-=result.y*simd_dot(bend,result.y);
            break;
        }
    }
    result.x=unit(cross(result.y,fabsf(result.y.z)<.9f?Z:X));
    if(simd_length_squared(bend)>1.e-10f){
        float sign=simd_dot(result.x,bend)<0?-1.f:1.f;
        result.x=unit(bend)*sign;
        s.curve=sign*simd_length(bend);
    }
    result.z=unit(cross(result.x,result.y));
    result.x=unit(cross(result.y,result.z));
    return result;
}
inline Measure measure(const Mesh& m){return frame(m).size;}

// Put the same complete object into the inventory's right-handed local frame.
// Positions only undergo translation and rotation. Range ownership, source
// intervals, knots, bark colours, foliage, and all cut surfaces travel with it.
inline ArtifactRef toArtifact(const Mesh& m,uint64_t id){
    if(!id)return {};
    auto basis=frame(m);
    auto s=basis.size;
    if(s.length<=0||s.diameter<=0||basis.grams<=0)return {};
    auto a=std::make_shared<Artifact>();
    a->id=id;
    a->seed=hash32(uint32_t(m.treeId)^uint32_t(m.treeId>>32)^m.limbs.front().uid);
    a->item=s.trunk?Item::Log:Item::Stick;
    a->setMass(milligrams(m));
    a->length=s.length;
    a->diameter=s.diameter;
    a->curve=s.curve;
    float slender=s.length/std::max(.001f,s.diameter);
    float grain=.802f+.194f*float(a->seed&255)/255.f;
    a->flex=saturate((slender-5.f)/25.f)*grain/(1.f+.068f*s.branches);
    a->shape=m;
    for(auto& v:a->shape.v){
        V3 n=V3{float(v.normal&255),float((v.normal>>8)&255),float((v.normal>>16)&255)}-127.5f;
        v=Vertex(basis.local(point(v)),unit(basis.rotate(n)),v.albedo,v.attrs);
    }
    for(auto& l:a->shape.limbs){
        l.a=basis.local(l.a);l.b=basis.local(l.b);
    }
    for(auto& g:a->shape.grids){
        g.origin=basis.local(g.origin);
        g.x=basis.rotate(g.x);g.y=basis.rotate(g.y);g.z=basis.rotate(g.z);
    }
    return a;
}

}
