#include "Mill.hpp"
#include "Tarn.hpp"
#include <cassert>
#include <cstdio>
#include <cstring>
#include <map>

using namespace sw;
namespace tp=treeparts;

static void close(V3 a,V3 b){
    assert(simd_distance(a,b)<.00001f);
}

// The surface of every unstruck limb must be present exactly once, on
// the side its attachment belongs to. Tips can hang back past the cut.
static void ownership(const Mesh& tree,tp::Cut hit,const Mesh& low,const Mesh& high){
    assert(tp::valid(low)&&tp::valid(high));
    assert(low.treeId==tree.treeId&&high.treeId==tree.treeId);
    auto a=tp::frame(low),b=tp::frame(high),whole=tp::frame(tree);
    assert(a.grams+b.grams==whole.grams);
    assert(fabsf(a.size.volume+b.size.volume-whole.size.volume)<.00001f);
    std::vector<int> counts(tree.limbs.size());
    for(const Mesh* piece:{&low,&high})for(auto& l:piece->limbs){
        assert(l.uid<tree.limbs.size());
        auto& original=tree.limbs[l.uid];
        counts[l.uid]++;
        if(int(l.uid)!=hit.limb){
            int ancestor=int(l.uid);
            while(ancestor>=0&&tree.limbs[ancestor].parent!=hit.limb)
                ancestor=tree.limbs[ancestor].parent;
            bool follows=ancestor>=0&&(hit.along==0||tree.limbs[ancestor].attach>hit.along);
            assert(follows==(piece==&high));
            assert(l.count==original.count&&l.grams==original.grams);
            assert(!std::memcmp(tree.v.data()+original.first,piece->v.data()+l.first,l.count*sizeof(Vertex)));
            continue;
        }
        // Integrate only triangles on the new end. Its winding must face
        // outward and its area must match the original polygonal taper.
        float area=0;
        for(unsigned i=l.first;i<l.first+l.count;i+=3){
            V3 p=tp::point(piece->v[i]),q=tp::point(piece->v[i+1]),r=tp::point(piece->v[i+2]);
            V3 n=cross(q-p,r-p);
            assert(simd_length_squared(n)>1.e-26f);
            auto on=[&](V3 x){return fabsf(simd_dot(x-hit.p,hit.axis))<.000012f;};
            if(!on(p)||!on(q)||!on(r))continue;
            assert(simd_dot(n,hit.axis)*(piece==&low?1:-1)>0);
            area+=.5f*simd_length(n);
        }
        float expected=.5f*l.sides*sinf(tau/l.sides)*sq(hit.radius);
        assert(fabsf(area-expected)<.002f*expected);
    }
    for(int i=0;i<int(counts.size());i++)assert(counts[i]==1+(i==hit.limb&&hit.along>0));
}

static int species(){
    int checked=0;
    for(int k=0;k<8;k++){
        Mesh tree;
        tp::record(tree,specimenId(0x360000,k));
        RNG r{uint32_t(807+k)};
        V3 base{13.43f,2.015f,9.67f};
        if(k<3)pine(tree,r,base,7.42f,0x36774a,k);
        else if(k<6)maple(tree,r,base,9.23f,0xff87a2,k-3);
        else fir(tree,r,base,5.36f,0x244854,k-6);
        assert(tp::valid(tree));
        auto& lower=tree.limbs[0];
        float minimum=(base.y+.36f-lower.a.y)/(lower.b.y-lower.a.y);
        Mesh stump=tree,body;
        assert(tp::split(stump,tp::cutAt(tree,0,minimum),body));
        for(auto& l:body.limbs)assert(l.role!=TreeRole::Root);
        for(int i=0;i<int(tree.limbs.size());i++){
            auto& l=tree.limbs[i];
            assert(!tp::locate(tree,l.b,int(l.first)).valid());
            for(float t:{.52f,0.f}){
                auto cut=tp::cutAt(tree,i,t);
                if(!cut.valid()){
                    assert(l.role==TreeRole::Foliage||l.role==TreeRole::Trunk||l.grams<2);
                    continue;
                }
                assert(tp::locate(tree,cut.p,int(l.first)).limb==i);
                Mesh low=tree,high;
                assert(tp::split(low,cut,high));
                ownership(tree,cut,low,high);
                ++checked;
            }
        }
    }
    return checked;
}

// A severed branch has a real bend and a leaf spray growing back past
// the trunk cut. Repose all original vertices through its inventory frame.
static void branch(){
    Mesh tree;
    tp::record(tree,41);
    V3 p{1.4f,2.2f,3.4f},elbow=p+X*.12f+Z*.56f,q=p+Z*1.12f;
    int trunk=tp::rod(tree,-1,TreeRole::Trunk,p-Y,p+Y,.13f,.09f,7,0x654332);
    int bough=tp::rod(tree,trunk,TreeRole::Branch,p,elbow,.036f,.026f,5,0x927335);
    int shoot=tp::rod(tree,bough,TreeRole::Extension,elbow,q,.026f,.012f,5,0x957135);
    size_t first=tree.v.size();
    tree.sprig(q,Y*.32f,X*.13f,Z,0x338c25,wind(Leaf,.68f));
    tp::foliage(tree,shoot,q,first);
    Mesh low=tree,high;
    auto cut=tp::cutAt(tree,0,.43f);
    assert(tp::split(low,cut,high));
    ownership(tree,cut,low,high);
    assert(low.limbs.size()==1&&high.limbs.size()==4);
    Mesh stick;
    assert(tp::split(high,tp::cutAt(high,1,0),stick));
    auto a=tp::toArtifact(stick,57);
    auto f=tp::frame(stick);
    assert(validArtifact(a)&&a->id==57&&a->item==Item::Stick);
    assert(a->shape.treeId==tree.treeId&&a->shape.limbs.size()==3);
    assert(a->grams==f.grams&&a->shape.v.size()==stick.v.size());
    assert(fabsf(a->length-1.12f)<.00001f&&fabsf(fabsf(a->curve)-.12f)<.00001f);
    assert(fabsf(a->diameter-.052f)<.00001f);
    close(a->shape.limbs[0].a,-Y*.56f);
    close(a->shape.limbs[1].b,Y*.56f);
    for(size_t i=0;i<stick.v.size();i++){
        auto& v=stick.v[i];
        auto& local=a->shape.v[i];
        close(f.world(tp::point(local)),tp::point(v));
        assert(local.attrs==v.attrs&&local.albedo==v.albedo);
    }
    Mesh rested=a->shape,tip;
    assert(tp::split(rested,tp::cutAt(rested,1,.45f),tip));
    assert(tp::frame(rested).grams+tp::frame(tip).grams==a->grams);
}

static void watertight(const Mesh& m){
    using P=std::array<float,3>;
    std::map<std::pair<P,P>,int> edges;
    for(size_t i=0;i<m.v.size();i+=3)for(int j=0;j<3;j++){
        auto& a=m.v[i+j];
        auto& b=m.v[i+(j+1)%3];
        P p{a.x,a.y,a.z},q{b.x,b.y,b.z};
        assert(p!=q);
        if(p>q)std::swap(p,q);
        edges[{p,q}]++;
    }
    for(auto [edge,count]:edges)assert(count==2);
}

static void repeated(){
    Mesh m;
    tp::record(m,1702);
    tp::rod(m,-1,TreeRole::Trunk,{9,2,3},{10,8,4},.21f,.053f,7,0x796643);
    for(int i=0;i<114;i++){
        auto hit=tp::cutAt(m,0,1.f/(115-i));
        auto before=m.limbs[0];
        Mesh end;
        assert(tp::split(m,hit,end));
        auto& a=m.limbs[0];
        auto& b=end.limbs[0];
        assert(a.grams+b.grams==before.grams&&a.u0==before.u0&&b.u1==before.u1&&a.u1==b.u0);
        assert(a.count<=3*168&&b.count<=3*168);
        if(i)watertight(m);
        watertight(end);
        m=std::move(end);
    }
    auto hit=tp::cutAt(m,0,.5f);
    Mesh other=m;
    assert(!tp::split(m,hit,other));
    assert(!tp::split(m,hit,m));
    assert(!tp::cutAt(m,0,1.f).valid());
    assert(!tp::cutAt(m,0,NAN).valid());
    assert(!std::memcmp(m.v.data(),other.v.data(),m.v.size()*sizeof(Vertex)));
    other.limbs[0].faces=33;
    assert(!tp::valid(other));
    other=m;
    other.limbs[0].parent=0;
    assert(!tp::valid(other));
    other=m;
    other.limbs[0].count+=3;
    assert(!tp::valid(other));
}

int main(){
    int n=species();
    branch();
    repeated();
    std::printf("Trees passed %d individual cuts, branch pose and 114 successive sealed cuts.\n",n);
}
