#include "Bed.hpp"
#include "Contact.hpp"
#include "Shaping.hpp"
#include "StoneContact.hpp"
#include "VertexRuns.hpp"
#include <cstdio>
#include <cstring>

using namespace sw;

// The scalar search starts at the containing cell, then visits neighbours
// in row order. Points on bisectors must select the same cell on both paths.
static int scalarSite(const Bed& bed,V2 p){
    if(!bed.inside(p))return -1;
    int x=std::min(int((p.x-bed.x0)*bed.perMetre),bed.cols-1);
    int z=std::min(int((p.y-bed.z0)*bed.perMetre),bed.rows-1);
    int best=bed.index(x,z);
    float closest=simd_length_squared(bed.sites[best]-p);
    for(int r=1;r<=2;r++){
        for(int j=z-r;j<=z+r;j++)for(int i=x-r;i<=x+r;i++){
            int id=bed.index(i,j);
            if(id<0)continue;
            float d=simd_length_squared(bed.sites[id]-p);
            if(d<closest){closest=d;best=id;}
        }
        if(closest<bed.pitch*bed.pitch)break;
    }
    return best;
}

static void terrain(){
    Bed bed;
    bed.style=BedStyle::Joined;
    bed.sites.resize(bed.count);
    for(int id=0;id<bed.count;id++)bed.sites[id]=bed.centre(id%bed.cols,id/bed.cols);
    auto check=[&](V2 p){assert(bed.at(p)==scalarSite(bed,p));};
    RNG random{87};
    for(int j=0;j<bed.rows;j++)for(int i=0;i<bed.cols;i++){
        auto site=bed.sites[bed.index(i,j)];
        check(bed.corner(i,j));
        check(site);
        check(bed.corner(i,j)+V2{random.f(),random.f()}*bed.pitch);
        if(i+1<bed.cols)check(.5f*(site+bed.sites[bed.index(i+1,j)]));
        if(j+1<bed.rows)check(.5f*(site+bed.sites[bed.index(i,j+1)]));
    }
    check(V2{bed.x0-1,bed.z0});
    check(V2{bed.x1,bed.z1});
    check(V2{nextafterf(bed.x1,0),nextafterf(bed.z1,0)});
}

static void layers(){
    for(bool taper:{false,true})for(bool links:{false,true}){
        auto profile=std::make_shared<WoodProfile>(.121f,taper?.043f:.012f,taper?.012f:.043f,
                                                   11,27,31,29,.004f);
        WoodField field(profile,links);
        auto check=[](const WoodField& f){
            std::vector<uint8_t> out(f.stride+1,255);
            for(int j=-1;j<=int(f.rows.size());j++){
                f.layer(j,out.data());
                assert(out.back()==255);
                for(int c=0;c<f.stride;c++)assert(out[c]==f.at(j,c));
            }
        };
        check(field);
        for(int j=0;j<31;j+=2)for(int c:{0,127,128,411,field.stride-1})
            field.set(j*field.stride+c,links?15:1);
        auto snapshot=field;
        field.set(8*field.stride+128,0);
        field.mask(3,25);
        check(snapshot);
        check(field);
    }
}

static void stone(){
    struct Surface {
        float ground(float,float)const{return -.2f;}
        V2 anchorSupport(uint32_t id)const{return {id==1?.03f:-.01f,0};}
    } world;
    Mesh all;
    StoneContact dense;
    // Keep the reference meshes below the subdivision threshold. Splitting
    // one broad cell into ordered batches preserves contact tie breaking.
    std::array<StoneContact,6> reference;
    RNG random{37};
    for(auto& contact:reference){
        Mesh batch;
        for(int i=0;i<96;i++){
            V3 p{random.range(.002f,.307f),random.range(0,.05f),random.range(.002f,.307f)};
            float size=i%12?.008f:.024f;
            batch.tri(p,p+Z*size+Y*.003f,p+X*size-Y*.001f,0,Stone|((i%3)<<16));
        }
        all.v.insert(all.v.end(),batch.v.begin(),batch.v.end());
        contact.maxLift(.03f);
        contact.build(batch);
    }
    dense.maxLift(.03f);
    dense.build(all);
    int hits=0;
    for(int n=0;n<6000;n++){
        float x=n%5?random.range(-.01f,.33f):(n%16)/48.f;
        V3 a{x,random.range(-.01f,.09f),random.range(0,.33f)};
        float side=n%3==0?.004f:n%3==1?.018f:.075f;
        V3 b=a+X*side+Y*.001f,c=a+Z*side-Y*.002f;
        StoneContact::Overlap actual,expected;
        dense.intersect(world,a,b,c,actual);
        V3 normal=Y,target=Y;
        float h=-.2f;
        for(auto& contact:reference){
            contact.intersect(world,a,b,c,expected);
            h=contact.height(world,a.xz,h,&target);
        }
        assert(dense.height(world,a.xz,-.2f,&normal)==h&&simd_equal(normal,target));
        assert(actual.gap==expected.gap&&simd_equal(actual.point,expected.point));
        assert(simd_equal(actual.normal,expected.normal));
        hits+=expected.gap<.0015f;
    }
    assert(hits>500);
}

static void traces(){
    ContactIndex index;
    Mesh mesh;
    RNG rng{619};
    auto append=[&](int count){
        for(int i=0;i<count;i++){
            V3 p{rng.range(.02f,.92f),rng.range(0,1),rng.range(.02f,.92f)};
            uint32_t anchor=i%64<48?1:i%3;
            mesh.tri(p,p+Z*.08f,p+X*.08f,0,Stone|(anchor<<16));
        }
    };
    append(509);
    index.build(mesh,0,true);
    for(int pass=0;pass<4;pass++){
        index.shifts={.15f*pass,-.2f*pass};
        // Erase a partial run, then exercise a short and a longer suffix.
        if(pass){
            int keep=pass==1?237:23;
            mesh.v.resize(keep*3);
            append(pass==2?4:315);
            index.build(mesh,keep*3,true);
        }
        int hits=0;
        for(int i=0;i<1500;i++){
            V3 a{rng.f(),rng.range(.2f,1.7f),rng.f()};
            V3 b=a+V3{rng.range(-.15f,.15f),-rng.range(.1f,1.2f),rng.range(-.15f,.15f)};
            int expected=-1,actual=-1;
            float limit=1.00001f;
            for(int k=0;k<int(mesh.v.size());k+=3){
                auto p=index.point(mesh.v[k]),u=index.point(mesh.v[k+1])-p,v=index.point(mesh.v[k+2])-p;
                p.y+=index.offset(mesh.v[k]);
                ContactIndex::Triangle tri{p,u,v,cross(u,v),k};
                if(tri.trace(a,b-a,limit))expected=k;
            }
            V3 point{};
            bool hit=index.trace(mesh,a,b,point,&actual);
            assert(hit==(limit<=1));
            if(hit){
                ++hits;
                assert(actual==expected&&simd_equal(point,a+(b-a)*limit));
            }
        }
        assert(hits>5);
    }
}

static void poses(){
    Mesh source,actual,expected;
    source.rod({},Y,.1f,.03f,23,0x483921,Timber);
    actual.tri({},X,Z,0,Grass);
    expected=actual;
    auto size=[&](size_t i){return i%7?source.v.size()-i%3:0;};
    auto pose=[](size_t i){return shaping::along(X*float(i),Y+Z*(.01f*i));};
    appendRuns(actual,161,size,[&](size_t i,Vertex* out){
        shaping::rigidVertices(out,source.v.data(),size(i),pose(i));
    });
    for(size_t i=0;i<161;i++){
        auto frame=pose(i);
        for(size_t k=0;k<size(i);k++){
            auto& v=source.v[k];
            expected.v.emplace_back(frame.point(shaping::xyz(v)),frame.direction(shaping::normal(v)),v.albedo,v.attrs);
        }
    }
    assert(expected.v.size()==actual.v.size());
    assert(!std::memcmp(actual.v.data(),expected.v.data(),actual.v.size()*sizeof(Vertex)));
}

int main(){
    terrain();
    layers();
    stone();
    traces();
    poses();
    puts("Terrain, grain layers, dense stone contacts, indexed rays and rigid poses match scalar references.");
}
