#pragma once
#include "Voronoi.hpp"
#include <memory>
#include <iterator>
#ifndef SW_WOOD_PITCH
#define SW_WOOD_PITCH .004f
#endif

namespace sw {

// A polygonal taper is monotone along its grain. For every transverse
// column store the number of occupied sites starting at its thicker end,
// plus the shared support with its three forward transverse neighbours. This
// lossless description gives each site its original integer address.
struct WoodProfile {
    struct Column {uint16_t n=0,x=0,z=0,diagonal=0;};
    float length,r0,r1;
    int sides,nx,nz,ny;
    std::vector<Column> columns;
    int order(int j)const{return r0>=r1?j:ny-1-j;}
    WoodProfile(float length,float r0,float r1,int sides,int nx,int ny,int nz,float pitch)
        :length(length),r0(r0),r1(r1),sides(sides),nx(nx),nz(nz),ny(ny),columns(nx*nz){
        std::vector<float> radii(ny);
        for(int j=0;j<ny;j++){
            float t=saturate((j+(r1>r0?1.f:0.f))*pitch/length);
            radii[order(j)]=blend(r0,r1,t);
        }
        // The separating axes are those of the grain's polygon and of
        // the six-sided Voronoi footprint. A side bond exists only when
        // the common edge itself intersects the taper.
        float inscribed=cosf(pi/sides);
        V2 normal[16],corner[16];
        for(int j=0;j<sides;j++){
            float a=j*tau/sides,b=a+pi/sides;
            normal[j]={cosf(b),sinf(b)};
            corner[j]={cosf(a),sinf(a)};
        }
        auto rows=[&](float radius){
            float limit=radius+1.e-7f;
            if(radii.back()>limit)return uint16_t(ny);
            if(radii.front()<=limit)return uint16_t(0);
            int lo=0,hi=ny;
            while(lo<hi){
                int mid=(hi+lo)/2;
                if(radii[mid]>limit)lo=mid+1;
                else hi=mid;
            }
            return uint16_t(lo);
        };
        for(int k=0;k<nz;k++){
            voronoi::Footprint f(k);
            V2 edgeAxis[6];
            float offset[16]{};
            for(int j=0;j<sides;j++){
                offset[j]=INFINITY;
                for(auto q:f.rim)offset[j]=std::min(offset[j],simd_dot(q,normal[j]));
            }
            for(int e=0;e<6;e++){
                auto d=f.rim[(e+1)%6]-f.rim[e];
                V2 n{d.y,-d.x};
                float h=0;
                for(int j=0;j<sides;j++)h=std::max(h,simd_dot(n,corner[j]));
                edgeAxis[e]=n/h;
            }
            for(int i=0;i<nx;i++){
                V2 base{float(i-nx/2)-.5f,float(k-nz/2)-.5f};
                float radius=0;
                for(int e=0;e<6;e++)
                    radius=std::max(radius,simd_dot(base+f.rim[e],edgeAxis[e]));
                for(int j=0;j<sides;j++)
                    radius=std::max(radius,(simd_dot(base,normal[j])+offset[j])/inscribed);
                auto& c=columns[k*nx+i];
                c.n=rows(radius*pitch);
                if(!c.n)continue;
                auto support=[&](int axis){
                    int e=f.edge(axis,1);
                    V2 a=base+f.rim[e],b=base+f.rim[(e+1)%6],d=b-a;
                    float left=0,right=0,threshold=INFINITY;
                    for(int j=0;j<sides;j++){
                        left=std::max(left,simd_dot(a,normal[j]));
                        right=std::max(right,simd_dot(b,normal[j]));
                        // The minimum radius on a segment occurs at
                        // an endpoint or a vertex ray of the taper.
                        float det=corner[j].x*d.y-corner[j].y*d.x;
                        if(fabsf(det)<1.e-8f)continue;
                        float t=(a.x*corner[j].y-a.y*corner[j].x)/det;
                        float r=(a.x*d.y-a.y*d.x)/det;
                        if(t>=0&&t<=1&&r>=0)threshold=std::min(threshold,r);
                    }
                    return rows(pitch*std::min(threshold,std::min(left,right)/inscribed));
                };
                if(i+1<nx)c.x=support(0);
                if(k+1<nz){
                    c.z=support(2);
                    if(unsigned(i+f.side)<unsigned(nx))c.diagonal=support(3);
                }
            }
        }
        for(int k=0;k<nz;k++)for(int i=0;i<nx;i++){
            int q=k*nx+i;
            auto& c=columns[q];
            if(c.x)c.x=std::min({c.n,c.x,columns[q+1].n});
            if(c.z)c.z=std::min({c.n,c.z,columns[q+nx].n});
            if(c.diagonal)c.diagonal=std::min({c.n,c.diagonal,columns[q+nx+((k&1)?1:-1)].n});
        }
    }
};

// Keep only touched pages. A snapshot, cut, handoff or rollback shares
// immutable columns and untouched pages. A writer owns its changed pages.
// Each page is a contiguous run within one transverse layer so a small
// notch in a long stem never allocates unrelated height bands.
struct WoodField {
    static constexpr int run=128;
    using Page=std::array<uint8_t,run>;
    struct Row {
        int x0=INT32_MAX,z0=INT32_MAX,x1=-1,z1=-1;
        std::vector<std::shared_ptr<Page>> pages;
        explicit Row(int count):pages(count){}
    };
    std::shared_ptr<const WoodProfile> base;
    std::vector<std::shared_ptr<Row>> rows;
    int first=0,last=0,stride=0;
    bool bonds=false;
    WoodField()=default;
    WoodField(std::shared_ptr<const WoodProfile> p,bool links):
        base(std::move(p)),rows(base->ny),last(base->ny),stride(base->nx*base->nz),bonds(links){}
    size_t size()const{return rows.size()*stride;}
    size_t storage()const{
        size_t n=rows.capacity()*sizeof(rows[0]);
        for(auto& r:rows)if(r){
            n+=sizeof(*r)+r->pages.capacity()*sizeof(r->pages[0]);
            for(auto& p:r->pages)if(p)n+=sizeof(*p);
        }
        return n;
    }
    void mask(int begin,int end){
        first=std::max(first,begin);last=std::min(last,end);
        for(int j=0;j<first;j++)rows[j].reset();
        for(int j=last;j<int(rows.size());j++)rows[j].reset();
    }
    uint8_t original(int j,int c)const{
        auto& p=base->columns[c];
        int t=base->order(j);
        if(!bonds)return t<p.n;
        return uint8_t((t<p.x)|(int(t<p.n&&base->order(j+1)<p.n&&j+1<base->ny)<<1)|((t<p.z)<<2)|((t<p.diagonal)<<3));
    }
    uint8_t read(int j,int c)const{
        auto& r=rows[j];
        if(r){
            auto& p=r->pages[c/run];
            if(p)return (*p)[c%run];
        }
        return original(j,c);
    }
    uint8_t at(int j,int c)const{
        if(j<first||j>=last)return 0;
        uint8_t v=read(j,c);
        return bonds&&j+1==last?v&~2u:v;
    }
    uint8_t operator[](int id)const{
        int j=id/stride;
        return at(j,id-j*stride);
    }
    // A section solver can stream a layer with no per-site indirection.
    void layer(int j,uint8_t* out)const{
        if(j<first||j>=last){std::fill_n(out,stride,0);return;}
        for(int c=0;c<stride;c++)out[c]=original(j,c);
        if(auto& r=rows[j]){
            for(int k=0;k<int(r->pages.size());k++)if(auto& p=r->pages[k])
                std::copy_n(p->data(),std::min(run,stride-k*run),out+run*k);
        }
        if(bonds&&j+1==last)for(int i=0;i<stride;i++)out[i]&=~2u;
    }
    void set(int id,uint8_t value){
        int j=id/stride,c=id-j*stride;
        auto& r=rows[j];
        if(!r)r=std::make_shared<Row>((stride+run-1)/run);
        else if(r.use_count()!=1)r=std::make_shared<Row>(*r);
        auto& p=r->pages[c/run];
        if(!p){
            p=std::make_shared<Page>();
            int begin=c/run*run;
            for(int n=begin;n<std::min(begin+run,stride);n++)(*p)[n-begin]=original(j,n);
        }else if(p.use_count()!=1)p=std::make_shared<Page>(*p);
        (*p)[c%run]=value;
        int k=c/base->nx,i=c-k*base->nx;
        r->x0=std::min(r->x0,i);r->x1=std::max(r->x1,i);
        r->z0=std::min(r->z0,k);r->z1=std::max(r->z1,k);
    }
    struct Ref {
        WoodField& field;
        int id;
        operator uint8_t()const{return static_cast<const WoodField&>(field)[id];}
        void operator=(uint8_t x){field.set(id,x);}
        void operator&=(uint8_t x){field.set(id,uint8_t(*this)&x);}
        void operator|=(uint8_t x){field.set(id,uint8_t(*this)|x);}
    };
    Ref operator[](int id){return {*this,id};}
    struct Iter {
        using value_type=uint8_t;
        using reference=uint8_t;
        using pointer=void;
        using difference_type=std::ptrdiff_t;
        using iterator_category=std::forward_iterator_tag;
        const WoodField* field;
        int id;
        uint8_t operator*()const{return (*field)[id];}
        Iter& operator++(){++id;return *this;}
        Iter operator++(int){Iter t=*this;++id;return t;}
        bool operator==(const Iter&)const=default;
    };
    Iter begin()const{return {this,0};}
    Iter end()const{return {this,int(size())};}
    bool operator==(const WoodField& b)const{return b.size()==size()&&std::equal(begin(),end(),b.begin());}
    bool operator==(const std::vector<uint8_t>& b)const{return b.size()==size()&&std::equal(begin(),end(),b.begin());}
};

// Material coordinates are fixed to the original grain, including when
// an irregular branch is cut free, moved and fitted into another object.
// A source atom is identified by the tree, the original limb and the cell.
struct WoodGrid {
    V3 origin{},x=X,y=Y,z=Z;
    float pitch=SW_WOOD_PITCH;
    int nx=0,ny=0,nz=0;
    uint32_t uid=0;
    // 0 outside this piece, 1 present, 2 excised. A positive bond is
    // stored at its lower address. X=1, Y=2, Z=4, staggered Z=8.
    WoodField state,bonds;
    void initialize(float length,float r0,float r1,int sides){
        auto taper=std::make_shared<WoodProfile>(length,r0,r1,sides,nx,ny,nz,pitch);
        state=WoodField(taper,false);
        bonds=WoodField(taper,true);
    }
    size_t storage()const{
        return state.storage()+bonds.storage()+(state.base?sizeof(WoodProfile)+
            state.base->columns.capacity()*sizeof(WoodProfile::Column):0);
    }
    void mask(int first,int last){state.mask(first,last);bonds.mask(first,last);}
    int layer()const{return nx*nz;}
    int cell(int i,int j,int k)const{
        if(unsigned(i)>=unsigned(nx)||unsigned(j)>=unsigned(ny)||unsigned(k)>=unsigned(nz))return -1;
        return (j*nz+k)*nx+i;
    }
    int ix(int id)const{return id%nx;}
    int iy(int id)const{return id/(nx*nz);}
    int iz(int id)const{return (id/nx)%nz;}
    V3 local(V3 p)const{
        V3 d=p-origin;
        return {simd_dot(x,d),simd_dot(y,d),simd_dot(z,d)};
    }
    V3 world(V3 p)const{return origin+x*p.x+y*p.y+z*p.z;}
    V3 center(int id)const{
        return world(voronoi::site({float(ix(id)),float(iy(id)),float(iz(id))})*pitch);
    }
    int at(V3 p)const{
        auto q=voronoi::address(local(p)/pitch);
        return cell(int(q.x),int(q.y),int(q.z));
    }
    bool solid(int id)const{return size_t(id)<state.size()&&state[id]==1;}
    bool removed(int id)const{return size_t(id)<state.size()&&state[id]==2;}
    int step(int axis)const{return axis==0?1:axis==1?layer():nx;}
    int adjacent(int id,int axis,int sign)const{
        int k=iz(id);
        return cell(ix(id)+voronoi::stepX(k,axis,sign),iy(id)+(axis==1?sign:0),k+voronoi::stepZ(axis,sign));
    }
    bool linked(int id,int axis)const{
        return size_t(id)<bonds.size()&&(bonds[id]&(1u<<axis));
    }
    bool sever(int id,int axis){
        if(!linked(id,axis))return false;
        bonds[id]&=uint8_t(~(1u<<axis));
        return true;
    }
    // Iterate only modified pages. Removal already destroys all incident
    // bonds, so serialize just the additional cuts between live sites.
    template<class F>void changes(F emit)const{
        int stride=layer();
        for(int j=state.first;j<state.last;j++){
            auto& s=state.rows[j];auto& b=bonds.rows[j];
            if(!s&&!b)continue;
            for(int r=0;r<int((s?s:b)->pages.size());r++){
                if((!s||!s->pages[r])&&(!b||!b->pages[r]))continue;
                for(int col=r*WoodField::run;col<std::min(stride,(r+1)*WoodField::run);col++){
                    int id=j*stride+col;
                    if(removed(id)){emit(id,uint8_t(16));continue;}
                    if(!solid(id))continue;
                    uint8_t lost=bonds.original(j,col)&~bonds[id];
                    if(!lost)continue;
                    for(int axis=0;axis<4;axis++)if((lost&(1<<axis))&&!solid(adjacent(id,axis,1)))lost&=~(1<<axis);
                    if(lost)emit(id,lost);
                }
            }
        }
    }
    bool erase(int id){
        if(!solid(id))return false;
        for(int axis=0;axis<4;axis++)sever(adjacent(id,axis,-1),axis);
        state[id]=2;
        bonds[id]=0;
        return true;
    }
};
}
