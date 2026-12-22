// Independent scalar occupancy, explicit bond graph and full-band flood.
// Check the compressed representation and its archive against this oracle.
float testPitch=.004f;
#define SW_WOOD_PITCH testPitch
#include "Archive.hpp"
#include <cassert>
#include <cstdio>
#include <random>

using namespace sw;

struct Dense {
    const WoodGrid& frame;
    std::vector<uint8_t> state,bonds;
    Dense(const TreeLimb& limb,const WoodGrid& g):frame(g),state(g.state.size()),bonds(g.state.size()){
        float length=simd_distance(limb.a,limb.b);
        for(int k=0;k<g.nz;k++)for(int i=0;i<g.nx;i++){
            V2 center=V2{float(i-g.nx/2),float(k-g.nz/2)}*g.pitch;
            float required=0,ax=0,az=0,e=g.pitch*.5f;
            for(unsigned side=0;side<limb.sides;side++){
                float a=side*tau/limb.sides,b=a+pi/limb.sides;
                V2 n{cosf(b),sinf(b)};
                ax=std::max(ax,copysignf(1,center.x)*cosf(a));
                az=std::max(az,copysignf(1,center.y)*sinf(a));
                required=std::max(required,(simd_dot(center,n)-e*(fabsf(n.x)+fabsf(n.y)))/cosf(pi/limb.sides));
            }
            required=std::max({required,(fabsf(center.x)-e)/ax,(fabsf(center.y)-e)/az});
            for(int j=0;j<g.ny;j++){
                float t=saturate((j+(limb.r1>limb.r0?1.f:0.f))*g.pitch/length);
                if(blend(limb.r0,limb.r1,t)>required+1.e-7f)state[g.cell(i,j,k)]=1;
            }
        }
        for(int j=0;j<g.ny;j++)for(int k=0;k<g.nz;k++)for(int i=0;i<g.nx;i++){
            int id=g.cell(i,j,k);
            if(state[id]!=1)continue;
            auto present=[&](int q){return q>=0&&state[q]==1;};
            bonds[id]=present(g.cell(i+1,j,k))|(present(g.cell(i,j+1,k))<<1)|(present(g.cell(i,j,k+1))<<2);
        }
    }
    void erase(int id){
        assert(state[id]==1);
        state[id]=2;bonds[id]=0;
        for(int axis=0;axis<3;axis++){
            int n=id-frame.step(axis);
            if(n>=0)bonds[n]&=~(1<<axis);
        }
    }
    void release(std::vector<int>& removed){
        int stride=frame.layer();
        auto [lo,hi]=std::minmax_element(removed.begin(),removed.end());
        int first=*lo/stride,last=*hi/stride;
        auto damaged=[&](int row){
            auto start=state.begin()+row*stride;
            return std::find(start,start+stride,2)!=start+stride;
        };
        while(first>0&&damaged(--first)){}
        while(last+1<frame.ny&&damaged(++last)){}
        int begin=first*stride,end=(last+1)*stride;
        std::vector<bool> seen(end-begin);
        std::vector<int> queue;
        auto visit=[&](int id){
            if(id<begin||id>=end||seen[id-begin]||state[id]!=1)return;
            seen[id-begin]=true;queue.push_back(id);
        };
        for(int k=0;k<stride;k++){visit(begin+k);visit(end-k-1);}
        if(queue.empty())return;
        while(!queue.empty()){
            int i=queue.back();queue.pop_back();
            for(int axis=0;axis<3;axis++){
                int delta=frame.step(axis);
                if(bonds[i]&(1<<axis))visit(i+delta);
                if(i>=delta&&(bonds[i-delta]&(1<<axis)))visit(i-delta);
            }
        }
        for(int i=begin;i<end;i++)if(state[i]==1&&!seen[i-begin]){
            erase(i);
            removed.push_back(i);
        }
    }
    void check(const WoodGrid& g)const{
        assert(g.state==state&&g.bonds==bonds);
        std::vector<uint8_t> row(g.layer());
        for(int j=0;j<g.ny;j++){
            g.bonds.layer(j,row.data());
            assert(std::equal(row.begin(),row.end(),bonds.begin()+j*g.layer()));
        }
    }
};

void replay(Mesh m){
    archive::Archive<false> save;
    save.geometry(m);
    Mesh recovered;
    archive::Archive<true> read{save.out};
    read.geometry(recovered);
    assert(read.cursor==save.out.size());
    auto& a=m.grids.front();auto& b=recovered.grids.front();
    assert(a.state==b.state&&a.bonds==b.bonds&&a.uid==b.uid);
    archive::Archive<false> repeat;
    repeat.geometry(recovered);
    assert(save.out==repeat.out);
}

static size_t trial(float low,float high,int sides,uint32_t seed){
    Mesh m;
    treeparts::record(m,seed);
    V3 base{6.76f,1.51f,11.8f};
    treeparts::rod(m,-1,TreeRole::Trunk,base,base+V3{.19f,.47f,-.11f},low,high,sides,0x75422a);
    auto& g=wood::activate(m,0);
    Dense dense(m.limbs.front(),g);
    dense.check(g);
    WoodGrid pristine=g;
    Dense reference=dense;
    std::mt19937 rng(seed);
    for(int pass=0;pass<5;pass++){
        std::vector<int> removed;
        int j=g.ny*(2+pass)/8;
        auto knock=[&](int id){
            if(id<0||!g.erase(id))return;
            removed.push_back(id);
            dense.erase(id);
        };
        int core=g.cell(g.nx/2,j,g.nz/2);
        if(!pass)for(int axis=0;axis<3;axis++)for(int sign:{-1,1})knock(core+g.step(axis)*sign);
        for(int n=0;n<120;n++){
            int k=int(rng()%g.nz);
            int i=int(rng()%std::max(1,g.nx/2));
            if(pass&1)i=g.nx-i-1;
            int id=g.cell(i,j+int(rng()%9)-4,k);
            if(id<0)continue;
            if(n&1)knock(id);
            else{
                int axis=int(rng()%3);
                bool intact=dense.bonds[id]&(1<<axis);
                assert(g.sever(id,axis)==intact);
                dense.bonds[id]&=~(1<<axis);
            }
        }
        if(removed.empty())continue;
        auto exact=removed;
        dense.release(exact);
        kerf::releaseUnsupported(g,removed);
        assert(exact==removed);
        dense.check(g);
        if(!pass)assert(g.removed(core));
    }
    reference.check(pristine);
    replay(m);
    int mid=g.ny/2;
    auto lowPiece=g,highPiece=g;
    lowPiece.mask(0,mid);highPiece.mask(mid,g.ny);
    for(int id=0;id<int(g.state.size());id++){
        if(g.iy(id)<mid)assert(lowPiece.state[id]==g.state[id]&&!highPiece.state[id]);
        else assert(highPiece.state[id]==g.state[id]&&!lowPiece.state[id]);
        if(g.iy(id)==mid-1)assert(!lowPiece.linked(id,1));
    }
    Mesh half=m;
    half.grids[0]=lowPiece;replay(half);
    half.grids[0]=highPiece;replay(half);
    return g.state.size();
}

int main(){
    size_t count=0;
    for(float mm:{10.f,5.f,4.f,2.5f}){
        testPitch=mm*.001f;
        for(int sides:{5,7,10}){
            count+=trial(.052f,.017f,sides,1307+sides);
            count+=trial(.024f,.051f,sides,1309+sides);
            count+=trial(.047f,.047f,sides,2001+sides);
        }
    }
    printf("Checked %zu sites in 36 tapered, flared and straight rods, including split masks and archive replay.\n",count);
}
